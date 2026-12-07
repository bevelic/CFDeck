import { readFileSync } from 'node:fs'
import assert from 'node:assert/strict'
import { URL } from 'node:url'
import { log } from 'node:console'

const read = file => readFileSync(new URL('../src-tauri/' + file, import.meta.url), 'utf8')
const manifest = read('build.rs').match(/const COMMANDS: &\[&str\] = &\[([\s\S]*?)\];/)?.[1]
const permissions = read('permissions/workspace.toml').match(/commands\.allow = \[([\s\S]*?)\]/)?.[1]
const handler = read('src/lib.rs').match(/tauri::generate_handler!\[([\s\S]*?)\]\)/)?.[1]
assert.ok(manifest && permissions && handler, 'Could not find all three Tauri command lists')

const names = value => Array.from(value.matchAll(/"(\w+)"/g), item => item[1]).sort()
const registered = Array.from(handler.matchAll(/\b(?:commands|native(?:_tray_drop|_share)?)::(\w+),/g), item => item[1]).sort()
assert.equal(new Set(registered).size, registered.length, 'A Tauri handler was registered twice')
assert.deepEqual(names(manifest), registered, 'Tauri app manifest does not match the invoke handlers')
assert.deepEqual(names(permissions), registered, 'Workspace permission list does not match the invoke handlers')
log(`Verified ${registered.length} registered CFDeck workspace commands.`)
