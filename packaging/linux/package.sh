#!/usr/bin/env bash
# Builds the Linux programs and packs them in target/package/TronicPrinterUSB-<version>-linux-x86_64.tar.gz.
#
# The window toolkit (Rune) hides graphics chips whose Vulkan driver is not fully compliant, such as
# old Intel ones, and draws on the processor instead, which kept four cores busy. The copy built here
# has one change: it may use them. WGPU_ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER=0 hides them again.
set -euo pipefail
cd "$(dirname "$0")/../.."

url=https://github.com/anomalyco/rune
rev=$(sed -n 's/^rune = .*rev = "\([0-9a-f]*\)".*/\1/p' Cargo.toml)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
rune=$PWD/target/rune-src

if [ "$(git -C "$rune" rev-parse HEAD 2>/dev/null)" != "$rev" ]; then
    rm -rf "$rune"
    git init -q "$rune"
    git -C "$rune" fetch -q --depth 1 "$url" "$rev"
    git -C "$rune" checkout -q FETCH_HEAD
fi
git -C "$rune" checkout -q -- crates/rune/src/render.rs
sed -i '/descriptor.flags.remove(wgpu::InstanceFlags::VALIDATION_INDIRECT_CALL);/a\        if std::env::var_os("WGPU_ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER").is_none_or(|v| v != "0") { descriptor.flags |= wgpu::InstanceFlags::ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER; }' "$rune/crates/rune/src/render.rs"
grep -q WGPU_ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER "$rune/crates/rune/src/render.rs"

# The lock file names the unchanged Rune: it is put back afterwards.
cp Cargo.lock target/Cargo.lock.before
trap 'mv target/Cargo.lock.before Cargo.lock' EXIT
patch="patch.\"$url\""
cargo build --release \
    --config "$patch.rune.path=\"$rune/crates/rune\"" \
    --config "$patch.rune-kit.path=\"$rune/crates/rune-kit\"" \
    --config "$patch.rune-fx.path=\"$rune/crates/rune-fx\""

out=target/package
folder=$out/TronicPrinterUSB
rm -rf "$out"
mkdir -p "$folder"
install -m755 target/release/tronic-printer target/release/tronic-print target/release/tronic-mcp packaging/linux/add-to-menu.sh "$folder/"
install -m644 packaging/linux/70-tronic-printer.rules packaging/linux/README.txt "$folder/"
install -m644 assets/icon-256.png "$folder/tronic-printer.png"
install -m644 LICENSE "$folder/LICENSE.txt"
install -m644 assets/icons/LICENSE "$folder/LICENSE-icons.txt"
install -d "$folder/licences"
install -m644 assets/pictures/*.md assets/pictures/*.txt "$folder/licences/"
tar -C "$out" -czf "$out/TronicPrinterUSB-$version-linux-x86_64.tar.gz" TronicPrinterUSB
ls -l "$out"
