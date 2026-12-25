import { invoke } from '@tauri-apps/api/core'
import type { Config } from '../types'

/** The second engine, as `hustler.rs` finds it on this PC. */
export interface HustlerStatus {
  state: 'missing' | 'needsSetup' | 'ready'
  /** Set up once, for another version of Hustler or of the game. */
  changed: boolean
  folder: string
}

export const hustlerStatus = (config: Config) => invoke<HustlerStatus>('hustler_status', { config })
export const removeHustler = (config: Config) => invoke<HustlerStatus>('remove_hustler', { config })
