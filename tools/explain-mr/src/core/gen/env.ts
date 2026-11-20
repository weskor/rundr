// The environment the model CLI runs in. An allowlist first (only what a subscription login
// needs to start: where the binary and its config live, locale, proxy and CA settings), then a
// denylist over what is left, so a key can never arrive under a name the allowlist lets through.

const ALLOW_EXACT: Record<string, true> = {
  PATH: true,
  HOME: true,
  USER: true,
  LOGNAME: true,
  SHELL: true,
  LANG: true,
  TERM: true,
  TMPDIR: true,
  CLAUDE_CONFIG_DIR: true,
  HTTP_PROXY: true,
  HTTPS_PROXY: true,
  NO_PROXY: true,
  http_proxy: true,
  https_proxy: true,
  no_proxy: true,
  SSL_CERT_FILE: true,
  NODE_EXTRA_CA_CERTS: true,
};

const ALLOW_PREFIX: readonly string[] = ['LC_', 'XDG_', 'MISE_'];

/**
 * Names that carry a credential whatever their prefix. A superset of the pattern in
 * ARCHITECTURE.md section 4 (`API_KEY|AUTH_TOKEN|ACCESS_TOKEN|SECRET`): any `TOKEN`, `PASSWORD`
 * or `CREDENTIAL` goes too, which also covers allowlisted prefixes such as `MISE_GITHUB_TOKEN`.
 */
const DENY_PATTERN = /(API_?KEY|TOKEN|SECRET|PASSWORD|CREDENTIAL)/i;

/** Provider namespaces: nothing under these reaches the child, key or not. */
const DENY_PREFIX: readonly string[] = [
  'ANTHROPIC_',
  'OPENAI_',
  'GEMINI_',
  'GOOGLE_',
  'OPENROUTER_',
  'AWS_',
  'AZURE_',
  'CLAUDE_CODE_USE_',
];

/** Pure: the child environment for the model CLI, built from the parent's. */
export function buildChildEnv(parent: NodeJS.ProcessEnv): NodeJS.ProcessEnv {
  const child: NodeJS.ProcessEnv = {};
  for (const [name, value] of Object.entries(parent)) {
    if (value === undefined) continue;
    if (Object.hasOwn(ALLOW_EXACT, name) || ALLOW_PREFIX.some((prefix) => name.startsWith(prefix))) {
      child[name] = value;
    }
  }
  for (const name of Object.keys(child)) {
    const upper = name.toUpperCase();
    if (DENY_PATTERN.test(name) || DENY_PREFIX.some((prefix) => upper.startsWith(prefix))) {
      delete child[name];
    }
  }
  return child;
}
