#!/bin/sh
# SPDX-FileCopyrightText: 2026 jlreq contributors
#
# SPDX-License-Identifier: MIT OR Apache-2.0

set -eu

if [ "$#" -ne 1 ]; then
	echo "usage: package-binaries.sh RUST-TARGET" >&2
	exit 2
fi

target=$1
case ${target} in
'' | *[!A-Za-z0-9._-]*)
	echo "RUST-TARGET contains an unsafe path character: ${target}" >&2
	exit 2
	;;
*windows*) suffix=.exe ;;
*) suffix= ;;
esac

root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
package_id=$(cargo pkgid --locked -p xtask --manifest-path "${root}/Cargo.toml")
version=${package_id##*#}
version=${version##*@}
name=jlreq-${version:?missing workspace version}-${target}
dist=${root}/target/dist

mkdir -p "${dist}"
scratch=$(mktemp -d "${dist}/.package-${target}.XXXXXX")
stage=${scratch}/${name}
mkdir -p "${stage}"

cleanup() {
	rm -r "${scratch}"
}
trap cleanup EXIT HUP INT TERM

cargo build --locked --release --target "${target}" -p jlreq-conformance --bins

for binary in jlreq-conformance jlreq-sample-engine; do
	cp "${root}/target/${target}/release/${binary}${suffix}" "${stage}/"
done
cp "${root}/README.md" "${stage}/"
cp "${root}/LICENSES/MIT.txt" "${stage}/LICENSE-MIT"
cp "${root}/LICENSES/Apache-2.0.txt" "${stage}/LICENSE-APACHE"

if [ -n "${suffix}" ]; then
	candidate=${scratch}/${name}.zip
	(cd "${scratch}" && 7z a -bd -tzip "${candidate}" "${name}" >/dev/null)
	listing=$(7z l -slt "${candidate}" | sed -n 's/^Path = //p' | tr '\134' '/')
else
	candidate=${scratch}/${name}.tar.gz
	tar -czf "${candidate}" -C "${scratch}" "${name}"
	listing=$(tar -tzf "${candidate}")
fi

for required in "jlreq-conformance${suffix}" "jlreq-sample-engine${suffix}" README.md LICENSE-MIT LICENSE-APACHE; do
	printf '%s\n' "${listing}" | grep -Fx "${name}/${required}" >/dev/null || {
		echo "${candidate} is missing ${name}/${required}" >&2
		exit 1
	}
done

size=$(wc -c <"${candidate}" | tr -d ' ')
test "${size}" -le 52428800 || {
	echo "${candidate} exceeds the 50 MiB binary-archive limit" >&2
	exit 1
}

archive=${dist}/${candidate##*/}
mv -f "${candidate}" "${archive}"
if command -v sha256sum >/dev/null 2>&1; then
	(cd "${dist}" && sha256sum --binary "$(basename "${archive}")" >"$(basename "${archive}").sha256")
else
	(cd "${dist}" && shasum -a 256 --binary "$(basename "${archive}")" >"$(basename "${archive}").sha256")
fi

echo "${archive}"
