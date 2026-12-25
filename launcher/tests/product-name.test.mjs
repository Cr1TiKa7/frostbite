import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'

const config = JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8'))

test('Windows shows the launcher under the name in its title bar', () => {
  assert.equal(config.productName, 'Frostbite')
  assert.equal(config.app.windows[0].title, config.productName)
})

test('the identifier stays, because it names the folder with the settings', () => {
  assert.equal(config.identifier, 'app.skuza.vodka')
})
