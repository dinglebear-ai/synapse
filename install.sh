#!/usr/bin/env bash
# =============================================================================
# install.sh — One-line installer for Synapse
#
# TEMPLATE: Replace the values in the "CONFIGURATION" section below with your
#           service's actual binary name, URL, and version.
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/dinglebear-ai/synapse/main/install.sh | bash
#   # or locally:
#   bash install.sh
#
# What this script does:
#   1. Detects the host OS and architecture
#   2. Downloads the pre-built binary from GitHub releases
#   3. Installs it to ~/.local/bin (no root required)
#   4. Verifies the installation with --version
#
# Requirements: Linux x86_64 or macOS arm64, curl, tar, sha256sum or shasum
# =============================================================================

set -euo pipefail

# ── CONFIGURATION — edit these values for your service ───────────────────────

# GitHub org/repo.
REPO="dinglebear-ai/synapse"

# Binary name (matches Cargo.toml [[bin]] name).
BINARY_NAME="synapse"

# Service display name (shown in messages).
SERVICE_NAME="Synapse"

# TEMPLATE: Set a pinned version, or leave as "latest" to always install the
#           most recent release. Pinned is safer for production automation.
VERSION="${SYNAPSE_VERSION:-latest}"

# Install directory — default is ~/.local/bin (in PATH on most modern systems)
INSTALL_DIR="${SYNAPSE_INSTALL_DIR:-${HOME}/.local/bin}"

# ── END CONFIGURATION ─────────────────────────────────────────────────────────

# Colour support
if [[ -t 1 ]]; then
  C_GREEN='\033[0;32m' C_RED='\033[0;31m' C_YELLOW='\033[0;33m' C_BOLD='\033[1m' C_RESET='\033[0m'
else
  C_GREEN='' C_RED='' C_YELLOW='' C_BOLD='' C_RESET=''
fi

info()  { printf "${C_BOLD}[INFO]${C_RESET}  %s\n" "$*"; }
warn()  { printf "${C_YELLOW}[WARN]${C_RESET}  %s\n" "$*"; }
error() { printf "${C_RED}[ERROR]${C_RESET} %s\n" "$*" >&2; }
ok()    { printf "${C_GREEN}[OK]${C_RESET}    %s\n" "$*"; }

# ── Detect OS and architecture ────────────────────────────────────────────────

detect_platform() {
  case "$(uname -s):$(uname -m)" in
    Linux:x86_64|Linux:amd64) PLATFORM=x86_64 ;;
    Darwin:arm64) PLATFORM=macos-arm64 ;;
    *) error "Unsupported platform: $(uname -s)/$(uname -m)"
       error "Build from source: cargo install --git https://github.com/${REPO}"
       exit 1 ;;
  esac
  ARCHIVE_EXT="tar.gz"
}

# ── Resolve version ───────────────────────────────────────────────────────────

resolve_version() {
  if [[ "${VERSION}" == "latest" ]]; then
    info "Resolving latest release from GitHub..."
    # TEMPLATE: This uses the GitHub API — works for public repos.
    #           For private repos, you'd need GITHUB_TOKEN authentication.
    VERSION="$(
      curl -fsSL "https://api.github.com/repos/${REPO}/releases/latest" \
        | grep '"tag_name"' \
        | sed 's/.*"tag_name":[[:space:]]*"//;s/".*//'
    )"
    if [[ -z "${VERSION}" ]]; then
      error "Could not resolve latest version. Check that ${REPO} has releases."
      exit 1
    fi
    info "Latest version: ${VERSION}"
  fi
}

# ── Download and install ──────────────────────────────────────────────────────

download_and_install() (
  local tmp_dir
  tmp_dir="$(mktemp -d)"
  staged=""
  trap 'rm -rf -- "${tmp_dir}"; if [[ -n "${staged}" ]]; then rm -f -- "${staged}"; fi' EXIT

  # TEMPLATE: Replace with your release asset URL pattern. Common examples:
  #   https://github.com/org/repo/releases/download/vX.Y.Z/binary-linux-x86_64.tar.gz
  #   https://github.com/org/repo/releases/download/vX.Y.Z/binary-x86_64-unknown-linux-musl.tar.gz
  local base_url="https://github.com/${REPO}/releases/download/${VERSION}"
  local archive="${BINARY_NAME}-${PLATFORM}.${ARCHIVE_EXT}"
  local url="${base_url}/${archive}"

  info "Downloading ${SERVICE_NAME} ${VERSION} for ${PLATFORM}..."
  info "URL: ${url}"

  if ! curl --proto '=https' --proto-redir '=https' --max-redirs 5 --connect-timeout 15 --max-time 120 -fsSL --progress-bar "${url}" -o "${tmp_dir}/${archive}"; then
    error "Download failed: ${url}"
    error "Check that ${REPO}/releases has a complete release for ${PLATFORM}; select a previous qualified tag with SYNAPSE_VERSION if needed."
    exit 1
  fi

  # Verify the per-asset SHA256 file published by release.yml.
  local sums_url="${url}.sha256"
  info "Verifying checksum..."
  curl --proto '=https' --proto-redir '=https' --max-redirs 5 --connect-timeout 15 --max-time 30 -fsSL \
    "${sums_url}" -o "${tmp_dir}/${archive}.sha256"
  if command -v sha256sum >/dev/null; then
    (cd "${tmp_dir}" && sha256sum --check --strict "${archive}.sha256")
  else
    (cd "${tmp_dir}" && shasum -a 256 -c "${archive}.sha256")
  fi
  ok "Checksum verified"

  info "Extracting..."
  local listing entry
  listing="$(tar -tzvf "${tmp_dir}/${archive}")"
  entry="${listing##* }"
  if [[ "$(printf '%s\n' "${listing}" | wc -l)" -ne 1 || "${listing:0:1}" != "-" || ( "${entry}" != "${BINARY_NAME}" && "${entry}" != "./${BINARY_NAME}" ) ]]; then
    error "Archive must contain exactly one regular ${BINARY_NAME} entry"
    exit 1
  fi
  tar -xzf "${tmp_dir}/${archive}" -C "${tmp_dir}"

  # TEMPLATE: The binary might be at the root of the archive, or in a subdirectory.
  #           Adjust the find pattern if needed.
  local binary
  binary="$(find "${tmp_dir}" -type f -name "${BINARY_NAME}" | head -1)"
  if [[ -z "${binary}" ]]; then
    error "Binary '${BINARY_NAME}' not found in archive"
    exit 1
  fi

  mkdir -p "${INSTALL_DIR}"
  local destination previous staged previous_staged
  destination="${INSTALL_DIR}/${BINARY_NAME}"
  previous="${destination}.previous"
  staged="$(mktemp "${INSTALL_DIR}/.${BINARY_NAME}.new.XXXXXX")"
  install -m 755 "${binary}" "${staged}"
  if ! verify_binary "${staged}"; then
    rm -f -- "${staged}"
    error "Candidate verification failed; the existing installation is unchanged."
    exit 1
  fi
  if [[ -f "${destination}" ]]; then
    previous_staged="$(mktemp "${INSTALL_DIR}/.${BINARY_NAME}.previous.XXXXXX")"
    cp -p "${destination}" "${previous_staged}"
    mv -f "${previous_staged}" "${previous}"
  fi
  mv -f "${staged}" "${destination}"
  ok "Installed ${BINARY_NAME} to ${INSTALL_DIR}/${BINARY_NAME}"
  if [[ -f "${previous}" ]]; then
    ok "Previous binary preserved at ${previous}"
  fi
)

# ── Verify installation ───────────────────────────────────────────────────────

verify_binary() {
  local candidate="$1" output expected
  expected="${BINARY_NAME} ${VERSION#v}"
  if ! output="$("${candidate}" --version 2>&1)"; then
    error "Binary could not execute --version"
    return 1
  fi
  if [[ "${output}" != "${expected}" ]]; then
    error "Binary version did not match the requested release: expected ${expected}"
    return 1
  fi
  ok "${output}"
}

verify_installation() {
  verify_binary "${INSTALL_DIR}/${BINARY_NAME}" || return 1
  if ! command -v "${BINARY_NAME}" &>/dev/null; then
    warn "${INSTALL_DIR} is not in your PATH."
    warn "Add the selected install directory to your shell PATH."
  fi
  ok "${SERVICE_NAME} installed successfully"
}

# ── Setup (optional) ──────────────────────────────────────────────────────────

post_install_message() {
  printf '\n'
  printf '%b=== Next steps ===%b\n' "${C_BOLD}" "${C_RESET}"
  # TEMPLATE: Customize these instructions for your service.
  printf '  1. Copy the example config:   cp .env.example .env\n'
  printf '  2. Edit .env and set:         SYNAPSE_MCP_HOST, SYNAPSE_MCP_PORT\n'
  printf '  3. Generate an auth token:    openssl rand -hex 32\n'
  printf '  4. Start the server:          %s serve\n' "${BINARY_NAME}"
  printf '  5. Check health:              curl http://localhost:40080/health\n'
  printf '\n'
  printf '  Or deploy with Docker:        docker compose up -d\n'
  printf '\n'
  printf '  Full docs: https://github.com/%s\n' "${REPO}"
  printf '\n'
}

# ── Main ──────────────────────────────────────────────────────────────────────

main() {
  printf '%b%s%b\n' "${C_BOLD}" "$(printf '=%.0s' {1..60})" "${C_RESET}"
  printf '%b  %s Installer%b\n' "${C_BOLD}" "${SERVICE_NAME}" "${C_RESET}"
  printf '%b%s%b\n\n' "${C_BOLD}" "$(printf '=%.0s' {1..60})" "${C_RESET}"

  detect_platform
  resolve_version
  download_and_install
  verify_installation
  post_install_message
}

main "$@"
