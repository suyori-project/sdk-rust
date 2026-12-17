#!/usr/bin/env bash
set -euo pipefail

contracts_dir="${1:-../contracts}"
repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

if [ ! -f "${contracts_dir}/buf.yaml" ]; then
  echo "Expected suyori-project/contracts checkout at: ${contracts_dir}" >&2
  exit 1
fi

commit_sha="$(git -C "${contracts_dir}" rev-parse HEAD)"
(
  cd "${contracts_dir}"
  buf build --as-file-descriptor-set -o "${repo_root}/crates/suyori-contracts/descriptor.bin"
)

cat > "${repo_root}/contracts.lock" <<EOF
repository = "https://github.com/suyori-project/contracts"
commit = "${commit_sha}"
contract_version = "v1"
EOF

echo "Synced descriptor.bin to contracts commit ${commit_sha}"
