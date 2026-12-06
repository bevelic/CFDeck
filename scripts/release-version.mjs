import { appendFileSync, readFileSync } from 'node:fs'
import { URL } from 'node:url'
import process from 'node:process'
import { log } from 'node:console'

const read = path => readFileSync(new URL(path, import.meta.url), 'utf8').replace(/\r\n/g, '\n')
const npm = JSON.parse(read('../package.json'))
const tauri = JSON.parse(read('../src-tauri/tauri.conf.json'))
const cargo = read('../src-tauri/Cargo.toml').match(/\[package\][^[]*\nversion\s*=\s*"([^"\n]+)"/)?.[1]
const lockedPackage = read('../src-tauri/Cargo.lock').match(/\[\[package\]\]\nname = "cfdeck"\nversion = "([^"\n]+)"/)?.[1]
const versions = [npm.version, tauri.version, cargo, lockedPackage]
if (!/^\d+\.\d+\.\d+$/.test(npm.version) || versions.some(version => version !== npm.version)) {
  throw new Error('CFDeck version must match in package.json, tauri.conf.json, Cargo.toml and Cargo.lock.')
}
const tag = 'v' + npm.version
if (process.argv.includes('--tag') && (process.env.GITHUB_REF_TYPE !== 'tag' || process.env.GITHUB_REF_NAME !== tag)) {
  throw new Error('The release tag must match the repository version: ' + tag)
}
if (process.env.GITHUB_ENV) appendFileSync(process.env.GITHUB_ENV, 'CFDECK_VERSION=' + npm.version + '\n')
log(tag)
