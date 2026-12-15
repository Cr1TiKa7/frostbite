//! A short identifier of the translator's sources, for telling before a
//! release whether the translations users keep on disk survive it.
//!
//! `shader_cache::build` keys every cached translation by a BLAKE3 of the
//! translator's sources (`larp_shader::sources()` and `shader_cache.rs`, read
//! without comments and spacing) and of the host it runs on. This is the
//! source part alone, so it is the same on every machine: when two builds
//! print the same id, the sources the cache key reads are the same, and a
//! cache made by one is kept by the other (unless the host or a `LARP_`
//! translation switch differs). It lives in a file of its own because
//! `shader_cache.rs` is itself hashed: a change there rebuilds every user's
//! cache. `normalize` below is a copy of `shader_cache::hash_source_normalized`
//! and has to stay one.

fn normalize(hash: &mut blake3::Hasher, source: &str) {
    let bytes = source.as_bytes();
    let mut norm = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let mut in_str = false;
    let mut in_char = false;
    let mut block_depth = 0usize;
    let mut last_ws = true;
    while i < bytes.len() {
        let b = bytes[i];
        if block_depth > 0 {
            if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                block_depth += 1;
                i += 2;
            } else if b == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                block_depth -= 1;
                i += 2;
                if block_depth == 0 && !last_ws {
                    norm.push(b' ');
                    last_ws = true;
                }
            } else {
                i += 1;
            }
            continue;
        }
        if in_str {
            norm.push(b);
            if b == b'\\' && i + 1 < bytes.len() {
                norm.push(bytes[i + 1]);
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            last_ws = false;
            i += 1;
            continue;
        }
        if in_char {
            norm.push(b);
            if b == b'\\' && i + 1 < bytes.len() {
                norm.push(bytes[i + 1]);
                i += 2;
                continue;
            }
            if b == b'\'' {
                in_char = false;
            }
            last_ws = false;
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            block_depth = 1;
            i += 2;
            continue;
        }
        if b.is_ascii_whitespace() {
            if !last_ws {
                norm.push(b' ');
                last_ws = true;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_str = true;
        } else if b == b'\'' && i + 2 < bytes.len() && (bytes[i + 1] == b'\\' || bytes[i + 2] == b'\'') {
            in_char = true;
        }
        norm.push(b);
        last_ws = false;
        i += 1;
    }
    while norm.last() == Some(&b' ') {
        norm.pop();
    }
    hash.update(&(norm.len() as u64).to_le_bytes());
    hash.update(&norm);
}

/// Sixteen hex digits naming this build's translator sources.
pub fn translator_id() -> String {
    let mut hash = blake3::Hasher::new();
    for source in larp_shader::sources().iter().copied().chain([include_str!("shader_cache.rs")]) {
        normalize(&mut hash, source);
    }
    hash.finalize().to_hex()[..16].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id_of(source: &str) -> String {
        let mut hash = blake3::Hasher::new();
        normalize(&mut hash, source);
        hash.finalize().to_hex()[..16].to_owned()
    }

    #[test]
    fn comments_and_spacing_do_not_change_it() {
        let plain = "fn a() { let x = 1; }";
        let noisy = "fn a() {\n    // a note\n    let x   =   1; /* aside */\n}";
        assert_eq!(id_of(plain), id_of(noisy));
    }

    #[test]
    fn code_and_strings_do_change_it() {
        let base = id_of("fn a() { let x = 1; }");
        assert_ne!(base, id_of("fn a() { let x = 2; }"));
        assert_ne!(id_of("let s = \"a  b\";"), id_of("let s = \"a b\";"));
        assert_ne!(id_of("let s = \"// kept\";"), id_of("let s = \"\";"));
    }

    #[test]
    fn the_id_is_sixteen_hex_digits_and_stable() {
        let id = translator_id();
        assert_eq!(id.len(), 16);
        assert!(id.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(id, translator_id());
    }
}
