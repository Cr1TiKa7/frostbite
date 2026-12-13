use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use super::*;

pub(crate) struct QueueGate(ID3D12Fence, Sender<()>);

impl QueueGate {
    pub(crate) fn new(host: &Host, queue: usize, timeout: Duration) -> Self {
        Self::on_queue(host, &host.queues[queue], timeout)
    }

    fn on_queue(host: &Host, queue: &ID3D12CommandQueue, timeout: Duration) -> Self {
        let fence: ID3D12Fence =
            unsafe { host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }.unwrap();
        unsafe { queue.Wait(&fence, 1) }.unwrap();
        let (cancel, stopped) = channel();
        let watchdog_fence = fence.clone();
        // Keep a synchronous submission from hanging the suite if it
        // incorrectly waits for this queue before the test can resume it.
        std::thread::spawn(move || {
            if stopped.recv_timeout(timeout).is_err() {
                let _ = unsafe { watchdog_fence.Signal(1) };
            }
        });
        Self(fence, cancel)
    }

    pub(crate) fn is_closed(&self) -> bool {
        unsafe { self.0.GetCompletedValue() == 0 }
    }
}

impl Drop for QueueGate {
    fn drop(&mut self) {
        let result = unsafe { self.0.Signal(1) };
        let _ = self.1.send(());
        if !std::thread::panicking() {
            result.expect("release the host queue gate");
        }
    }
}

#[derive(Debug)]
pub(crate) struct QueueState {
    pub signalled: u64,
    pub completed: u64,
    pub waited_for_other: u64,
}

pub(crate) fn queue_state(host: &Host, queue: usize) -> QueueState {
    QueueState {
        signalled: host.signalled[queue].load(Ordering::Acquire),
        completed: unsafe { host.fences[queue].GetCompletedValue() },
        waited_for_other: host.waited.lock().unwrap_or_else(|e| e.into_inner())[queue],
    }
}

pub(crate) fn adapter_name(host: &Host) -> String {
    let adapter = host
        .adapter
        .as_ref()
        .expect("identify the test's D3D12 adapter");
    let description = unsafe { adapter.GetDesc1() }.expect("describe the test's D3D12 adapter");
    String::from_utf16_lossy(&description.Description)
        .trim_end_matches('\0')
        .to_owned()
}

#[test]
#[ignore = "requires a D3D12 adapter with graphics and copy queues"]
fn sparse_unmap_waits_for_pending_copies() {
    let host = host().expect("a D3D12 device with enhanced barriers");
    println!("D3D12 adapter: {}", adapter_name(host));
    let _submission = host.submitted.lock().unwrap();
    let gate = QueueGate::on_queue(host, &host.copy_queue, Duration::from_secs(5));
    let progress: ID3D12Fence =
        unsafe { host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }.unwrap();

    // Publish the queued gate through the same fence as an outstanding upload.
    COPIES_UNSIGNALLED.store(true, Ordering::Relaxed);
    host.signal_copies();
    let pending = host.copy_sent.load(Ordering::Acquire);

    let ordered = host.tiles_after_copies();
    host.tiles_send(false, |graphics| {
        let waited = host.copy_waited.lock().unwrap()[crate::queues::GRAPHICS];
        assert_eq!(waited == pending, ordered, "new mapping copy policy");
        unsafe { graphics.Signal(&progress, 1) }.unwrap()
    });
    if !ordered {
        wait_for_marker(&progress, 1);
    }
    assert!(gate.is_closed(), "the copy gate timed out before the unmap");

    host.tiles_send(true, |graphics| {
        assert_eq!(
            host.copy_waited.lock().unwrap()[crate::queues::GRAPHICS],
            pending,
            "the unmap reached the graphics queue before the copy wait"
        );
        unsafe { graphics.Signal(&progress, 2) }.unwrap();
    });
    assert!(unsafe { host.copy_fence.GetCompletedValue() } < pending);
    assert_eq!(unsafe { progress.GetCompletedValue() }, if ordered { 0 } else { 1 });

    drop(gate);
    wait_for_marker(&progress, 2);
    assert!(unsafe { host.copy_fence.GetCompletedValue() } >= pending);
}

fn wait_for_marker(fence: &ID3D12Fence, value: u64) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let completed = unsafe { fence.GetCompletedValue() };
        assert_ne!(
            completed,
            u64::MAX,
            "device removed waiting for marker {value}"
        );
        if completed >= value {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "timed out waiting for marker {value}"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
#[ignore = "requires a D3D12 adapter with tiled buffers and an isolated mapping queue"]
fn alias_tile_ranges_reach_the_graphics_queue() {
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;

    let host = host().expect("a D3D12 device with enhanced barriers");
    println!("D3D12 adapter: {}", adapter_name(host));
    let _submission = host.submitted.lock().unwrap();
    let tile = D3D12_DEFAULT_RESOURCE_PLACEMENT_ALIGNMENT as u64;
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: 8 * tile,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    };
    let heap_desc = D3D12_HEAP_DESC {
        SizeInBytes: 16 * tile,
        Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
        Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
        ..Default::default()
    };
    let mut heap: Option<ID3D12Heap> = None;
    // SAFETY: each mapping uses eight distinct tiles within this live heap.
    unsafe { host.device.CreateHeap(&heap_desc, &mut heap) }.unwrap();
    let heap = heap.unwrap();
    let mut resources = Vec::new();
    // Four inline runs, then eight single-tile runs with spilled arrays.
    for tiles in [[0, 1, 4, 5, 8, 9, 12, 13], [2, 6, 10, 14, 3, 7, 11, 15]] {
        let mut resource: Option<ID3D12Resource> = None;
        // SAFETY: a reserved row-major buffer, kept until the queue fence completes.
        unsafe { host.device.CreateReservedResource(&desc, D3D12_RESOURCE_STATE_COMMON, None, &mut resource) }.unwrap();
        let resource = resource.unwrap();
        assert!(crate::poolheap::map(&resource, &heap, &tiles));
        resources.push(resource);
    }
    let before = host.tiles_sent.load(Ordering::Relaxed);
    crate::poolheap::send(host);
    let after = host.tiles_sent.load(Ordering::Relaxed);
    assert_eq!(after, before + 1);
    wait_for_marker(&host.tiles_fence, after);
    // SAFETY: the device remains alive for the lifetime of the host.
    unsafe { host.device.GetDeviceRemovedReason() }.unwrap();
    crate::poolheap::send(host);
    assert_eq!(host.tiles_sent.load(Ordering::Relaxed), after);
}
