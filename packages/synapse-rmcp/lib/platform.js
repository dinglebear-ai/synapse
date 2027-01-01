"use strict";

const path = require("node:path");

function packageVersion() {
  return require("../package.json").version;
}

function binaryVersion() {
  return require("../package.json").binaryVersion || packageVersion();
}

function targetFor(platform = process.platform, arch = process.arch) {
  if (platform === "linux" && arch === "x64") {
    return {
      asset: "synapse-x86_64.tar.gz",
      binary: "synapse",
    };
  }

  if (platform === "darwin" && arch === "arm64") {
    return { asset: "synapse-macos-arm64.tar.gz", binary: "synapse" };
  }

  throw new Error(`Unsupported platform ${platform}/${arch}. Supported targets: linux/x64, darwin/arm64.`);
}

function releaseVersion(env = process.env) {
  const raw = env.SYNAPSE_RMCP_BINARY_VERSION || env.SYNAPSE_RMCP_VERSION || binaryVersion();
  return raw.startsWith("v") ? raw : `v${raw}`;
}

function releaseBaseUrl(env = process.env) {
  const repo = env.SYNAPSE_RMCP_REPO || "dinglebear-ai/synapse";
  return env.SYNAPSE_RMCP_RELEASE_BASE_URL || `https://github.com/${repo}/releases/download`;
}

function downloadUrl(target, env = process.env) {
  return `${releaseBaseUrl(env)}/${releaseVersion(env)}/${target.asset}`;
}

function installRoot() {
  return path.resolve(__dirname, "..", "vendor");
}

function binaryPath(platform = process.platform, arch = process.arch) {
  const target = targetFor(platform, arch);
  return path.join(installRoot(), target.binary);
}

module.exports = {
  binaryVersion,
  binaryPath,
  downloadUrl,
  releaseBaseUrl,
  installRoot,
  packageVersion,
  releaseVersion,
  targetFor,
};
