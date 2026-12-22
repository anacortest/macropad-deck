# Source from the repository root before Cargo. Encoded flags preserve spaces
# in source paths and keep existing flags supplied by the caller.
flags=${CARGO_ENCODED_RUSTFLAGS:-}
if [[ -z "$flags" && -n ${RUSTFLAGS:-} ]]; then
    read -ra args <<< "$RUSTFLAGS"
    printf -v flags '%s\x1f' "${args[@]}"
    flags=${flags%$'\x1f'}
fi
for mapping in "$HOME=/build/user" "${CARGO_HOME:-$HOME/.cargo}=/build/cargo" "$PWD=/build/macro-deck"; do
    flags+=$'\x1f'"--remap-path-prefix=$mapping"
done
export CARGO_ENCODED_RUSTFLAGS="${flags#$'\x1f'}"

check_release_paths() {
    python3 - "$@" <<'PY'
from pathlib import Path
import sys
for file in sys.argv[1:]:
    data = Path(file).read_bytes()
    for path in (Path.home(), Path.cwd()):
        if path != Path("/") and any(str(path).encode(enc) in data for enc in ("utf8", "utf-16le")):
            sys.exit(f"Refusing to package {file} with a local build path. Rebuild with release-paths.sh.")
PY
}
