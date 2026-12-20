const { appendFileSync } = require("node:fs");

// Only JavaScript actions receive the runner's cache credentials.
const names = [
  "ACTIONS_CACHE_URL",
  "ACTIONS_RESULTS_URL",
  "ACTIONS_CACHE_SERVICE_V2",
  "ACTIONS_RUNTIME_TOKEN",
];
const lines = names.map((name) => {
  const value = process.env[name];
  if (!value || /[\r\n]/.test(value)) {
    throw new Error(`Missing or invalid ${name}`);
  }
  return `${name}=${value}\n`;
});

console.log(`::add-mask::${process.env.ACTIONS_RUNTIME_TOKEN.replaceAll("%", "%25")}`);
appendFileSync(process.env.GITHUB_ENV, lines.join("") + "SCCACHE_GHA_ENABLED=true\n");
