// Starts the engine and the development window together: node scripts/dev.mjs
import { spawn } from 'node:child_process'
import { randomBytes } from 'node:crypto'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const env = { ...process.env, REDACTOR_TOKEN: randomBytes(32).toString('hex'), REDACTOR_PORT: '4517' }
const run = (cmd, args, cwd) => spawn(cmd, args, { cwd, env, stdio: 'inherit' })
const all = [
  run('cargo', ['run', '--release', '-p', 'redactor-server'], root),
  run('npm', ['run', 'dev'], join(root, 'web')),
]
const stop = () => all.forEach((p) => p.kill())
process.on('SIGINT', stop)
process.on('SIGTERM', stop)
all.forEach((p) => p.on('exit', stop))
