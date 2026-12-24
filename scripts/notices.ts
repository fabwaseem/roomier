// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Writes src-tauri/THIRD-PARTY-NOTICES.txt: everything that ships with Roomier
// and the licence texts that must travel with it. Stops if a text is missing.
//   node scripts/notices.ts          write the file
//   node scripts/notices.ts --check  only say whether it is up to date
import { execSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

interface Part {
  name: string;
  version: string;
  licence: string;
  source: string;
  texts: string[];
}

interface Metadata {
  packages: {
    id: string;
    name: string;
    version: string;
    license: string | null;
    source: string | null;
    manifest_path: string;
    license_file: string | null;
  }[];
  resolve: {
    root: string;
    nodes: { id: string; deps: { pkg: string; dep_kinds: { kind: string | null }[] }[] }[];
  };
}

const OUT = "src-tauri/THIRD-PARTY-NOTICES.txt";
const own = (file: string) => fs.readFileSync(path.join("src-tauri/licenses", file), "utf8");
const run = (cmd: string) =>
  execSync(cmd, { encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "ignore"] });
const LICENCE_FILE = /^(un)?licen[cs]e|^copying|^copyright|^notice/i;

/** Licence files of a package, at its top or in a folder made for them. */
function textsIn(dir: string): string[] {
  return fs
    .readdirSync(dir, { withFileTypes: true })
    .filter((e) => LICENCE_FILE.test(e.name))
    .flatMap((e) => {
      const at = path.join(dir, e.name);
      if (!e.isDirectory()) return [at];
      return fs.readdirSync(at).map((f) => path.join(at, f));
    })
    .filter((f) => fs.statSync(f).isFile() && !/\.(rs|js|ts|html|json)$/i.test(f))
    .map((f) => fs.readFileSync(f, "utf8"));
}

/** Crates without a licence file of their own. */
function missingText(name: string): string[] {
  if (name.startsWith("tauri-specta")) return [own("tauri-specta.txt")];
  if (name.startsWith("specta")) return [own("specta.txt")];
  if (name.startsWith("webview2-com")) return [own("webview2-rs.txt")];
  if (name === "alloc-stdlib") return [own("alloc-stdlib.txt")];
  if (/^(objc2|block2$|dispatch2$)/.test(name)) return [own("objc2.txt")];
  if (name.startsWith("dlopen2")) return [own("dlopen2.txt")];
  if (name === "libappindicator-sys") return [own("libappindicator.txt")];
  return [];
}

const SYSTEMS = [
  "x86_64-pc-windows-msvc",
  "x86_64-unknown-linux-gnu",
  "aarch64-apple-darwin",
  "x86_64-apple-darwin",
];

/** One list for all systems, so every build carries the same file. */
function crates(): Part[] {
  const all = new Map(SYSTEMS.flatMap(cratesOn).map((p) => [`${p.name} ${p.version}`, p]));
  return [...all.values()];
}

function cratesOn(system: string): Part[] {
  const m: Metadata = JSON.parse(
    run(
      `cargo metadata --format-version 1 --locked --filter-platform ${system} --manifest-path src-tauri/Cargo.toml`,
    ),
  );
  const nodes = new Map(m.resolve.nodes.map((n) => [n.id, n]));
  const used = new Set<string>();
  const next = [m.resolve.root];
  for (let id = next.pop(); id; id = next.pop()) {
    if (used.has(id)) continue;
    used.add(id);
    // Tools that only run while building do not ship.
    for (const d of nodes.get(id)?.deps ?? []) if (d.dep_kinds.some((k) => k.kind === null)) next.push(d.pkg);
  }
  const all = m.packages
    .filter((p) => used.has(p.id) && p.source !== null)
    .map((p) => {
      const dir = path.dirname(p.manifest_path);
      const texts = textsIn(dir);
      if (texts.length === 0 && p.license_file)
        texts.push(fs.readFileSync(path.join(dir, p.license_file), "utf8"));
      return {
        name: p.name,
        version: p.version,
        licence: p.license ?? "see its text",
        source: `https://crates.io/crates/${p.name}/${p.version}`,
        texts: texts.length > 0 ? texts : missingText(p.name),
      };
    });
  // The same Mozilla licence as its neighbours from the same project.
  const mozilla = all.find((p) => p.name === "cssparser")?.texts ?? [];
  for (const p of all) if (p.name === "selectors" && p.texts.length === 0) p.texts = mozilla;
  return all;
}

function packages(): Part[] {
  const byLicence: Record<string, { name: string; versions: string[]; paths: string[] }[]> = JSON.parse(
    run("pnpm licenses list --prod --json"),
  );
  const list = Object.entries(byLicence).flatMap(([licence, ps]) =>
    ps.flatMap((p) =>
      p.versions.map((version, i) => ({ name: p.name, version, licence, dir: p.paths[i] ?? "" })),
    ),
  );
  // Its base styles are part of the built page.
  const css = JSON.parse(fs.readFileSync("node_modules/tailwindcss/package.json", "utf8"));
  list.push({ name: css.name, version: css.version, licence: css.license, dir: "node_modules/tailwindcss" });
  return list.map(({ dir, ...p }) => ({
    ...p,
    source: `https://www.npmjs.com/package/${p.name}/v/${p.version}`,
    texts: textsIn(dir),
  }));
}

const plain = (html: string) =>
  html
    .replace(/<\/?(p|div|h\d|li|pre|br|ul)[^>]*>/g, "\n")
    .replace(/<[^>]+>/g, "")
    .replaceAll("&lt;", "<")
    .replaceAll("&gt;", ">")
    .replaceAll("&quot;", '"')
    .replace(/&#(x?)([0-9a-f]+);/gi, (_, x, n) => String.fromCodePoint(Number.parseInt(n, x ? 16 : 10)))
    .replaceAll("&amp;", "&");

/** The standard library, from the notices that come with the compiler. */
function standardLibrary(): Part {
  const docs = path.join(run("rustc --print sysroot").trim(), "share/doc/rust");
  const html = fs.readFileSync(path.join(docs, "COPYRIGHT-library.html"), "utf8");
  const [head = "", rest = ""] = html.split(/<h2 id="out-of-tree-dependencies">/);
  const tree = head.slice(head.indexOf('<h2 id="in-tree-files">'));
  // Of its outside parts, these are linked into programs.
  const linked = rest
    .split("<h3>")
    .filter((s) =>
      /^\S+ (addr2line|adler2|cfg-if|foldhash|gimli|hashbrown|libc|memchr|miniz_oxide|object|rustc-demangle|windows-link|windows-targets)-\d/.test(
        s,
      ),
    );
  if (tree.length < 500 || linked.length === 0)
    throw new Error("The notices of the Rust compiler have a new form.");
  const names = fs
    .readdirSync(path.join(docs, "licenses"))
    .filter((f) => tree.includes(f.replace(".txt", "")));
  return {
    name: "Rust standard library",
    version: run("rustc --version").split(" ")[1] ?? "",
    licence: "MIT OR Apache-2.0, with parts under other licences",
    source: "https://github.com/rust-lang/rust",
    texts: [
      plain(tree),
      ...linked.map((s) => plain(`<h3>${s}`)),
      ...names.map((f) => fs.readFileSync(path.join(docs, "licenses", f), "utf8")),
    ],
  };
}

const other: Part[] = [
  standardLibrary(),
  {
    name: "SQLite",
    version: "as bundled in libsqlite3-sys",
    licence: "Public domain",
    source: "https://www.sqlite.org/copyright.html",
    texts: ["The authors of SQLite have dedicated its code to the public domain. No licence is needed."],
  },
  {
    name: "Microsoft WebView2 loader",
    version: "as bundled in webview2-com-sys, Windows only",
    licence: "BSD-3-Clause",
    source: "https://www.nuget.org/packages/Microsoft.Web.WebView2",
    texts: [own("webview2-loader.txt")],
  },
  {
    name: "NSIS",
    version: "Windows installer and uninstaller only",
    licence: "zlib, with parts under other licences",
    source: "https://nsis.sourceforge.io",
    texts: [own("nsis.txt")],
  },
  {
    name: "nsis_tauri_utils",
    version: "Windows installer and uninstaller only",
    licence: "MIT OR Apache-2.0",
    source: "https://github.com/tauri-apps/nsis-tauri-utils",
    texts: [own("nsis-tauri-utils.txt")],
  },
];

const APPIMAGE = `
The AppImage for Linux also holds unchanged libraries of Ubuntu 24.04, such as
WebKitGTK, GTK and GLib. Most are under the GNU Lesser General Public License.
They are separate files inside the image and can be replaced. The licence of
each is in the image under usr/share/doc, and the source of each package is at
https://packages.ubuntu.com. The deb and rpm packages use the libraries of your
own system instead.`.trim();

const byName = (a: Part, b: Part) =>
  a.name < b.name ? -1 : a.name > b.name ? 1 : a.version < b.version ? -1 : 1;
const npm = packages().sort(byName);
const groups: [string, Part[]][] = [
  ["Fonts", npm.filter((p) => p.name.startsWith("@fontsource"))],
  ["Parts of the window (npm)", npm.filter((p) => !p.name.startsWith("@fontsource"))],
  ["Parts of the program (Rust crates)", crates().sort(byName)],
  ["Other parts", other],
];
const bare = groups.flatMap(([, ps]) => ps).filter((p) => !p.texts.some((t) => t.trim().length > 40));
if (bare.length > 0) throw new Error(`No licence text for: ${bare.map((p) => p.name).join(", ")}`);

// The same text is printed once, whoever uses it.
const texts = new Map<string, { text: string; users: string[] }>();
for (const [, ps] of groups)
  for (const p of ps)
    for (const raw of p.texts) {
      const text = raw
        .replace(/^\uFEFF/, "")
        .replace(/\r\n?/g, "\n")
        .replace(/[ \t]+$/gm, "")
        .replace(/\n{3,}/g, "\n\n")
        .trim();
      const same = text.replace(/\s+/g, " ").toLowerCase();
      if (!same) continue;
      const t = texts.get(same) ?? { text, users: [] };
      const who = `${p.name} ${p.version}`;
      if (!t.users.includes(who)) t.users.push(who);
      texts.set(same, t);
    }

const rule = "=".repeat(78);
const out = [
  "Third-party notices for Roomier",
  "",
  "Roomier contains the parts listed here. Each keeps its own licence. The first",
  "section names them, their licences and where their source code is. The second",
  "holds the licence texts. Where a part offers a choice of licences, all of the",
  "texts it came with are included.",
  "",
  "Roomier itself is under the GNU Affero General Public License, version 3 only.",
  "",
  "The list covers Windows, Linux and macOS. Some parts are used on one of them only.",
  "",
  APPIMAGE,
  ...groups.flatMap(([title, ps]) => [
    "",
    rule,
    `${title}: ${ps.length}`,
    rule,
    "",
    ...ps.flatMap((p) => [`${p.name} ${p.version}`, `    ${p.licence}`, `    ${p.source}`]),
  ]),
  "",
  rule,
  `Licence texts: ${texts.size}`,
  rule,
  ...[...texts.values()].flatMap((t) => [
    "",
    "-".repeat(78),
    `Used by: ${t.users.join(", ")}`,
    "-".repeat(78),
    "",
    t.text,
  ]),
  "",
].join("\n");

if (process.argv.includes("--check")) {
  if (fs.readFileSync(OUT, "utf8") !== out) throw new Error("Out of date. Run: node scripts/notices.ts");
  console.log("Up to date.");
} else {
  fs.writeFileSync(OUT, out);
  console.log(
    `${groups.map(([t, ps]) => `${t} ${ps.length}`).join(", ")}, ${texts.size} texts, ${out.length} characters`,
  );
}
