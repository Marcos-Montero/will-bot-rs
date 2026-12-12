#!/usr/bin/env python3
"""Archive the clean checkout, build inputs, and exact Cargo dependency sources."""
# SPDX-License-Identifier: GPL-3.0-only
import gzip
import io
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile


def normalise(info):
    info.uid = info.gid = 0
    info.uname = info.gname = ""
    info.mtime = epoch
    info.pax_headers = {}
    return info


epoch = int(subprocess.check_output(["git", "show", "-s", "--format=%ct", "HEAD"]))
with tempfile.TemporaryDirectory() as temp_dir:
    staging = Path(temp_dir)
    subprocess.run(["cargo", "vendor", "--locked", "--versioned-dirs", staging / "vendor"],
                   check=True, stdout=subprocess.DEVNULL)
    config = staging / ".cargo/config.toml"
    config.parent.mkdir()
    config.write_text('[source.crates-io]\nreplace-with = "vendored-sources"\n'
                      '[source.vendored-sources]\ndirectory = "vendor"\n')
    tracked = subprocess.check_output(["git", "archive", "--prefix=will-bot-rs/", "HEAD"])
    dest = Path("dist/source.tar.gz")
    with dest.with_suffix(".tmp").open("wb") as raw, \
            gzip.GzipFile(filename="", mode="wb", fileobj=raw, mtime=0) as compressed, \
            tarfile.open(fileobj=compressed, mode="w|") as archive, \
            tarfile.open(fileobj=io.BytesIO(tracked)) as source:
        for info in source:
            archive.addfile(normalise(info), source.extractfile(info) if info.isfile() else None)
        archive.add(config, arcname="will-bot-rs/.cargo/config.toml", filter=normalise)
        archive.add(staging / "vendor", arcname="will-bot-rs/vendor", filter=normalise)
    os.replace(dest.with_suffix(".tmp"), dest)
