const { appendFileSync } = require("node:fs");

// Only JavaScript actions receive the runner's cache credentials.
function enableCache() {
  const { ACTIONS_RUNTIME_TOKEN: token, GITHUB_ENV: file } = process.env;
  for (const name of [
    "ACTIONS_CACHE_URL",
    "ACTIONS_RESULTS_URL",
    "ACTIONS_CACHE_SERVICE_V2",
    "ACTIONS_RUNTIME_TOKEN",
    "GITHUB_ENV",
  ]) {
    if (/[\r\n]/.test(process.env[name])) {
      throw new Error(`Invalid ${name}`);
    }
  }
  if (!token || !file) return;

  const names = [];
  if (/^(true|1)$/i.test(process.env.ACTIONS_CACHE_SERVICE_V2) && process.env.ACTIONS_RESULTS_URL) {
    names.push("ACTIONS_RESULTS_URL", "ACTIONS_CACHE_SERVICE_V2");
  }
  if (process.env.ACTIONS_CACHE_URL) names.push("ACTIONS_CACHE_URL");
  if (!names.length) return;

  names.push("ACTIONS_RUNTIME_TOKEN");
  const lines = names.map((name) => `${name}=${process.env[name]}\n`);
  console.log(`::add-mask::${token.replaceAll("%", "%25")}`);
  appendFileSync(file, lines.join("") + "SCCACHE_GHA_ENABLED=true\n");
}

enableCache();
