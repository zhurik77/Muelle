"""Generate notices from the same Windows dependency tree that Tauri packages.

Run after pnpm install. Pass --offline to require a prepopulated Cargo cache.
The output lives alongside the ignored Tauri binaries, never in source control.
"""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
SETTINGS = ROOT / "apps/settings"
OUTPUT = SETTINGS / "src-tauri/binaries/THIRD-PARTY-NOTICES.txt"
CARGO = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))
TARGET = "x86_64-pc-windows-msvc"

HEADER = """DockTempo
Powered by MacUniverse IT

Based on Muelle. Copyright (c) 2026 Muelle contributors.
The accompanying LICENSE contains the original MIT terms.
https://github.com/crafter-station/Muelle

Weather data from Open-Meteo (https://open-meteo.com/) and MET Norway
(https://docs.api.met.no/doc/License), with city search by GeoNames
(https://www.geonames.org/) via Open-Meteo. CC BY 4.0
https://creativecommons.org/licenses/by/4.0/
Temperatures are rounded and hourly values grouped for display.
Automatic city names by BigDataCloud (https://www.bigdatacloud.com/).

Windows integrations
The Microsoft WebView2 Loader has separate license and notice documents
from the Rust bindings. See the Windows SDK documents below.
https://www.nuget.org/packages/Microsoft.Web.WebView2/1.0.3800.47/License
Installer based on NSIS (https://nsis.sourceforge.io/License) and Tauri.

Production dependency inventory
Rust entries refer to unmodified crate sources. Download an exact version at
https://crates.io/crates/NAME/VERSION. This includes the MPL-2.0 components.
JavaScript packages are available at https://www.npmjs.com/package/NAME/v/VERSION.
Numbers in brackets reference the full license and notice texts below.
"""


def rust_packages(offline):
    command = ["cargo", "tree", "--locked", "--target", TARGET, "--edges", "normal",
               "--prefix", "none", "--format", "{p}\t{l}",
               "-p", "muelle", "-p", "muelle-settings", "-p", "muelle-hook"]
    if offline:
        command.append("--offline")
    tree = subprocess.check_output(command, cwd=ROOT, text=True, encoding="utf-8")
    packages = {}
    for line in tree.splitlines():
        if not line.strip():
            continue
        ident, license_id = line.removesuffix(" (*)").split("\t", 1)
        name, version, *_ = ident.split()
        if name == "muelle" or name.startswith("muelle-"):
            continue
        version = version.removeprefix("v")
        if (name, version) in packages:
            continue
        folder = f"{name}-{version}"
        paths = sorted((CARGO / "registry/src").glob("index.crates.io-*/" + folder))
        if not paths:
            raise RuntimeError(f"No cached crates.io source for {folder}")
        packages[name, version] = (license_id, paths[0])
    return packages


def web_packages():
    packages = {}
    queue = [SETTINGS]
    while queue:
        base = queue.pop()
        manifest = json.loads((base / "package.json").read_text(encoding="utf-8"))
        if base != SETTINGS:
            key = manifest["name"], manifest["version"]
            if key in packages:
                continue
            packages[key] = (manifest["license"], base)
        for name in manifest.get("dependencies", {}):
            # pnpm symlinks resolve into .pnpm/<spec>/node_modules/<package>.
            for parent in (base, *base.parents):
                folder = parent / "node_modules" / name
                if (folder / "package.json").is_file():
                    queue.append(folder.resolve())
                    break
                if parent == ROOT:
                    raise RuntimeError(f"Run pnpm install before collecting notices for {name}")
            else:
                raise RuntimeError(f"Cannot locate installed JavaScript package {name}")
    return packages


def documents(folder):
    for directory, subdirs, names in os.walk(folder):
        subdirs[:] = sorted(d for d in subdirs if d != "node_modules")
        for name in sorted(names):
            if re.match(r"^(licen[cs]e|copying|notice|copyright)([-_.]|$)", name, re.I):
                file = Path(directory) / name
                if file.suffix.lower() not in {".rs", ".js", ".spdx"}:
                    text = file.read_text(encoding="utf-8-sig").strip()
                    if text:
                        yield text


def fallback(name, license_id, folder, rust):
    # Some workspace packages omit the shared repository license from the
    # published archive. Guard every fallback by its declared license.
    if name == "selectors" and license_id == "MPL-2.0":
        sibling = "cssparser"
    elif name == "alloc-stdlib" and license_id == "BSD-3-Clause":
        sibling = "alloc-no-stdlib"
    elif name in {"webview2-com", "webview2-com-sys", "webview2-com-macros"} and license_id == "MIT":
        revision = json.loads((folder / ".cargo_vcs_info.json").read_text(encoding="utf-8"))["git"]["sha1"]
        terms = (ROOT / "LICENSE").read_text(encoding="utf-8").split("\n\n", 2)[2].strip()
        return [f"https://github.com/wravery/webview2-rs/blob/{revision}/LICENSE\n\n"
                f"MIT License\n\nCopyright (c) 2021 Bill Avery\n\n{terms}"]
    else:
        raise RuntimeError(f"No license text for {name} ({license_id}). Review before distributing.")
    source = next(path for (package, _), (kind, path) in rust.items()
                  if package == sibling and kind == license_id)
    return [(source / "LICENSE").read_text(encoding="utf-8").strip()]


def webview2_documents(loader):
    # The static loader comes from webview2-com-sys, which omits the SDK's
    # two legal documents. Pin them to the exact x64 payload we compared.
    if sha256(loader.read_bytes()).hexdigest() != "89c6b872783b8f6c3cedbff618adb42082d455c615453ae10cfc753f1e8f25d8":
        raise RuntimeError("New WebView2 loader detected. Review the matching Microsoft SDK notices.")
    return ["Microsoft.Web.WebView2 1.0.3800.47 (x64) — LICENSE.txt", SDK_LICENSE,
            "Microsoft.Web.WebView2 1.0.3800.47 (x64) — NOTICE.txt", SDK_NOTICE]


def report(offline=False):
    rust = rust_packages(offline)
    texts = {}
    lines = [HEADER]
    for category, packages in (("Rust", rust), ("JavaScript", web_packages())):
        lines.append(category)
        for (name, version), (license_id, folder) in sorted(packages.items()):
            docs = list(documents(folder)) or fallback(name, license_id, folder, rust)
            ids = sorted({texts.setdefault(text, len(texts) + 1) for text in docs})
            references = " ".join(f"[{number}]" for number in ids)
            lines.append(f"{name} {version}  {license_id}  {references}")
        lines.append("")
    lines.extend(f"[{number}]\n{text}\n" for text, number in texts.items())
    for (name, _), (_, folder) in rust.items():
        if name == "webview2-com-sys":
            lines.extend(webview2_documents(folder / "x64/WebView2LoaderStatic.lib"))
    lines.append("")
    return "\n".join(lines)


# Official distribution documents extracted from Microsoft.Web.WebView2
# 1.0.3800.47.nupkg. Keep these files together with the verified loader.
SDK_LICENSE = """Copyright (C) Microsoft Corporation. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

   * Redistributions of source code must retain the above copyright
notice, this list of conditions and the following disclaimer.
   * Redistributions in binary form must reproduce the above
copyright notice, this list of conditions and the following disclaimer
in the documentation and/or other materials provided with the
distribution.
   * The name of Microsoft Corporation, or the names of its contributors\x20
may not be used to endorse or promote products derived from this
software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE."""

SDK_NOTICE = r"""NOTICES AND INFORMATION
Do Not Translate or Localize

This software incorporates material from third parties. Microsoft makes certain
open source code available at https://3rdpartysource.microsoft.com, or you may
send a check or money order for US $5.00, including the product name, the open
source component name, and version number, to:

Source Code Compliance Team
Microsoft Corporation
One Microsoft Way
Redmond, WA 98052
USA

Notwithstanding any other terms, you may reverse engineer this software to the
extent required to debug changes to any libraries licensed under the GNU Lesser
General Public License.

----------------------------------------------------------------

Antlr3.Runtime 3.5.2-rc1 - BSD 3-Clause

[The "BSD license"]
Copyright (c) 2011 The ANTLR Project
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:

 1. Redistributions of source code must retain the above copyright
    notice, this list of conditions and the following disclaimer.
 2. Redistributions in binary form must reproduce the above copyright
    notice, this list of conditions and the following disclaimer in the
    documentation and/or other materials provided with the distribution.
 3. Neither the name of the copyright holder nor the names of its
    contributors may be used to endorse or promote products derived from
    this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE AUTHOR ``AS IS'' AND ANY EXPRESS OR
IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES
OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED.
IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY DIRECT, INDIRECT,
INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT
NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF
THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

---------------------------------------------------------

---------------------------------------------------------

StringTemplate4 4.0.9-rc1 - BSD 3-Clause

[The "BSD license"]
Copyright (c) 2011 The ANTLR Project
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:

 1. Redistributions of source code must retain the above copyright
    notice, this list of conditions and the following disclaimer.
 2. Redistributions in binary form must reproduce the above copyright
    notice, this list of conditions and the following disclaimer in the
    documentation and/or other materials provided with the distribution.
 3. Neither the name of the copyright holder nor the names of its
    contributors may be used to endorse or promote products derived from
    this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE AUTHOR ``AS IS'' AND ANY EXPRESS OR
IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES
OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED.
IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY DIRECT, INDIRECT,
INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT
NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF
THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

---------------------------------------------------------"""


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--offline", action="store_true")
    inventory = report(parser.parse_args().offline)
    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    OUTPUT.write_text(inventory, encoding="utf-8", newline="\n")
    print(f"Generated {OUTPUT.name} ({OUTPUT.stat().st_size} bytes)")
