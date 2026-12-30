// Compares the dependencies in the lock files with the newest releases and with the known
// vulnerabilities at osv.dev. In CI it keeps the results in issues of the repository; without
// REPOSITORY_API it only prints them.
import { readFile } from 'node:fs/promises'

const read = (path) => readFile(new URL(`../${path}`, import.meta.url), 'utf8')

async function request(url, options = {}) {
  const headers = { 'User-Agent': 'dependency-check', 'Content-Type': 'application/json', ...options.headers }
  const response = await fetch(url, { ...options, headers, signal: AbortSignal.timeout(30_000) })
  if (!response.ok) throw new Error(`${options.method ?? 'GET'} ${url}: ${response.status}`)
  return response
}

// For requests that change nothing: one hiccup should not cost a week.
async function query(url, options) {
  try {
    return await request(url, options)
  } catch {
    await new Promise((resolve) => setTimeout(resolve, 3_000))
    return request(url, options)
  }
}

// Every locked package as { ecosystem, name, version, direct }.
function cargoPackages(lock) {
  const packages = lock.split('[[package]]').slice(1).map((entry) => ({
    name: /^name = "(.+)"$/m.exec(entry)[1],
    version: /^version = "(.+)"$/m.exec(entry)[1],
    external: /^source = /m.test(entry),
    dependencies: /^dependencies = \[([^\]]*)\]/m.exec(entry)?.[1] ?? '',
  }))
  // "name", or "name version" when several versions are locked.
  const wanted = packages
    .filter(({ external }) => !external)
    .flatMap(({ dependencies }) => [...dependencies.matchAll(/"([^"]+)"/g)].map(([, name]) => name))
  return packages
    .filter(({ external }) => external)
    .map(({ name, version }) => ({
      ecosystem: 'crates.io', name, version,
      direct: wanted.includes(name) || wanted.includes(`${name} ${version}`),
    }))
}

function npmPackages(lock) {
  const { '': root, ...packages } = JSON.parse(lock).packages
  const wanted = { ...root.dependencies, ...root.devDependencies }
  return Object.entries(packages).map(([path, entry]) => {
    const name = entry.name ?? path.slice(path.lastIndexOf('node_modules/') + 'node_modules/'.length)
    return { ecosystem: 'npm', name, version: entry.version, direct: path === `node_modules/${name}` && name in wanted }
  })
}

const numbers = (version) => version.split(/[+-]/)[0].split('.').map(Number)

function compare(a, b) {
  const [left, right] = [numbers(a), numbers(b)]
  const index = left.findIndex((number, i) => number !== right[i])
  return index === -1 ? 0 : left[index] - right[index]
}

// By semantic versioning, the first number other than zero tells about incompatible changes.
function isBreaking(from, to) {
  const [left, right] = [numbers(from), numbers(to)]
  const index = left.findIndex((number) => number !== 0)
  return left.slice(0, index + 1).some((number, i) => number !== right[i])
}

const LATEST = {
  async npm(name) {
    return (await (await query(`https://registry.npmjs.org/${name.replace('/', '%2f')}/latest`)).json()).version
  },
  async 'crates.io'(name) {
    const file = name.toLowerCase()
    const folder = file.length < 4 ? [file.length, ...(file.length === 3 ? [file[0]] : [])] : [file.slice(0, 2), file.slice(2, 4)]
    const index = await (await query(`https://index.crates.io/${[...folder, file].join('/')}`)).text()
    const releases = index.trim().split('\n').map((line) => JSON.parse(line))
    return releases.filter(({ vers, yanked }) => !yanked && !vers.includes('-')).map(({ vers }) => vers).sort(compare).at(-1)
  },
}

async function outdated(packages) {
  const updates = []
  const failed = []
  for (const dependency of packages.filter(({ direct }) => direct)) {
    try {
      const latest = await LATEST[dependency.ecosystem](dependency.name)
      if (latest && compare(latest, dependency.version) > 0) updates.push({ ...dependency, latest })
    } catch (error) {
      console.error(error)
      process.exitCode = 1
      failed.push(dependency)
    }
  }
  return { updates, failed }
}

async function vulnerable(packages) {
  // The same version may be locked in several places.
  const unique = new Map(packages.map((entry) => [`${entry.ecosystem} ${entry.name} ${entry.version}`, { ...entry, ids: [] }]))
  const all = [...unique.values()]
  let waiting = all.map((entry) => ({ entry }))
  for (let requests = 0; waiting.length > 0; requests++) {
    if (requests === 20) throw new Error('osv.dev: too many pages')
    const batch = waiting.splice(0, 500)
    const queries = batch.map(({ entry: { ecosystem, name, version }, page_token }) => ({
      package: { ecosystem, name }, version, page_token,
    }))
    const response = await query('https://api.osv.dev/v1/querybatch', { method: 'POST', body: JSON.stringify({ queries }) })
    const { results } = await response.json()
    if (results?.length !== batch.length) throw new Error('osv.dev: incomplete answer')
    results.forEach(({ vulns = [], next_page_token }, index) => {
      const { entry } = batch[index]
      entry.ids.push(...vulns.map(({ id }) => id))
      if (next_page_token) waiting.push({ entry, page_token: next_page_token })
    })
  }
  return all.filter(({ ids }) => ids.length > 0)
}

// Keeps one open issue with the given title, or none if there is nothing to say. As editing an
// issue notifies nobody, a comment lists those of the given marks that the old text did not have.
async function report(title, body, marks = []) {
  console.log(`# ${title}\n\n${body || 'Nothing.'}\n`)
  const api = process.env.REPOSITORY_API
  if (!api) return
  const send = (path, method, content) =>
    request(`${api}/issues${path}`, {
      method,
      headers: { Authorization: `token ${process.env.TOKEN}` },
      body: content && JSON.stringify(content),
    })
  const open = await (await send(`?state=open&type=issues&limit=50&q=${encodeURIComponent(title)}`, 'GET')).json()
  const issue = open.find((other) => other.title === title)
  if (!issue && body) await send('', 'POST', { title, body })
  else if (issue && !body) await send(`/${issue.number}`, 'PATCH', { state: 'closed' })
  else if (issue && issue.body !== body) {
    const added = marks.filter((mark) => !issue.body.includes(mark))
    // First, so that it is not lost if the next request fails.
    if (added.length > 0) await send(`/${issue.number}/comments`, 'POST', { body: `New: ${added.join(', ')}` })
    await send(`/${issue.number}`, 'PATCH', { body })
  }
}

const packages = [
  ...cargoPackages(await read('server/Cargo.lock')),
  ...npmPackages(await read('frontend/package-lock.json')),
]

async function reportVulnerabilities() {
  const risks = await vulnerable(packages)
  const link = (id) => `[${id}](https://osv.dev/vulnerability/${id})`
  const body = risks.map(({ ecosystem, name, version, ids }) =>
    `- \`${name}\` ${version} (${ecosystem}): ${ids.sort().map(link).join(', ')}`)
  const marks = new Set(risks.flatMap(({ ids }) => ids.map(link)))
  await report('Dependencies with known vulnerabilities', body.join('\n'), [...marks])
}

async function reportUpdates() {
  const { updates, failed } = await outdated(packages)
  const list = (breaking) =>
    updates
      .filter(({ version, latest }) => isBreaking(version, latest) === breaking)
      .map(({ ecosystem, name, version, latest }) => `- \`${name}\` ${version} → ${latest} (${ecosystem})`)
      .join('\n')
  const sections = [
    ['Compatible', list(false)],
    ['With breaking changes', list(true)],
    ['Could not be checked', failed.map(({ ecosystem, name }) => `- \`${name}\` (${ecosystem})`).join('\n')],
  ]
  await report(
    'Newer versions of dependencies',
    sections.filter(([, items]) => items).map(([heading, items]) => `## ${heading}\n\n${items}`).join('\n\n'),
  )
}

// A failure of one part does not stop the other.
for (const part of [reportVulnerabilities, reportUpdates]) {
  try {
    await part()
  } catch (error) {
    console.error(error)
    process.exitCode = 1
  }
}
