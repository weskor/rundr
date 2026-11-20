import { describe, expect, it } from 'vitest';
import { buildChildEnv } from '../../../src/core/gen/env';

/** Every key the brief names, plus the "and similar" ones the architecture lists. */
const SECRETS = {
  ANTHROPIC_API_KEY: 'sk-ant-1',
  OPENAI_API_KEY: 'sk-2',
  GEMINI_API_KEY: 'g-3',
  GOOGLE_API_KEY: 'g-4',
  OPENROUTER_API_KEY: 'or-5',
  ANTHROPIC_AUTH_TOKEN: 'tok-6',
  AWS_SECRET_ACCESS_KEY: 'aws-7',
};

describe('buildChildEnv', () => {
  it('must-pass rule 3: strips every API key the brief names when the parent has them all', () => {
    const child = buildChildEnv({ PATH: '/usr/bin', HOME: '/home/wes', ...SECRETS });
    for (const name of Object.keys(SECRETS)) expect(child).not.toHaveProperty(name);
    for (const value of Object.values(SECRETS)) expect(Object.values(child)).not.toContain(value);
    expect(child).toEqual({ PATH: '/usr/bin', HOME: '/home/wes' });
  });

  it('is an allowlist: a name nobody listed does not pass', () => {
    const child = buildChildEnv({
      PATH: '/usr/bin',
      EDITOR: 'vim',
      GITHUB_TOKEN: 'ghp',
      NODE_OPTIONS: '--require=/tmp/evil.js',
      LD_PRELOAD: '/tmp/evil.so',
      CLAUDE_CODE_USE_BEDROCK: '1',
      AWS_PROFILE: 'work',
      AZURE_OPENAI_ENDPOINT: 'https://example.invalid',
      EXPLAIN_MR_HOME: '/tmp/x',
    });
    expect(child).toEqual({ PATH: '/usr/bin' });
  });

  it('keeps what a subscription login needs to start', () => {
    const parent = {
      PATH: '/usr/bin',
      HOME: '/home/wes',
      USER: 'wes',
      LOGNAME: 'wes',
      SHELL: '/bin/zsh',
      LANG: 'en_GB.UTF-8',
      LC_ALL: 'en_GB.UTF-8',
      TERM: 'xterm',
      TMPDIR: '/tmp',
      XDG_CONFIG_HOME: '/home/wes/.config',
      MISE_DATA_DIR: '/home/wes/.local/share/mise',
      CLAUDE_CONFIG_DIR: '/home/wes/.claude',
      HTTP_PROXY: 'http://proxy:8080',
      HTTPS_PROXY: 'http://proxy:8080',
      NO_PROXY: 'localhost',
      http_proxy: 'http://proxy:8080',
      https_proxy: 'http://proxy:8080',
      no_proxy: 'localhost',
      SSL_CERT_FILE: '/etc/ssl/cert.pem',
      NODE_EXTRA_CA_CERTS: '/etc/ssl/extra.pem',
    };
    expect(buildChildEnv(parent)).toEqual(parent);
  });

  it('applies the denylist after the allowlist, so a secret under an allowed prefix is still removed', () => {
    const child = buildChildEnv({
      XDG_API_KEY: 'a',
      MISE_GITHUB_TOKEN: 'b',
      LC_SECRET: 'c',
      XDG_ACCESS_TOKEN: 'd',
      MISE_auth_token: 'e',
      XDG_DB_PASSWORD: 'f',
      XDG_RUNTIME_DIR: '/run/user/1000',
    });
    expect(child).toEqual({ XDG_RUNTIME_DIR: '/run/user/1000' });
  });

  it('is pure: the parent object is not changed and undefined values are dropped', () => {
    const parent: NodeJS.ProcessEnv = { PATH: '/usr/bin', ANTHROPIC_API_KEY: 'sk', TERM: undefined };
    const copy = { ...parent };
    const child = buildChildEnv(parent);
    expect(parent).toEqual(copy);
    expect(child).toEqual({ PATH: '/usr/bin' });
    expect(child).not.toBe(parent);
  });
});
