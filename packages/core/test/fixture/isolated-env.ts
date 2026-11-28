import path from "node:path"

export function isolatedEnvironment(home: string, temp: string) {
  const env = Object.fromEntries(
    Object.entries(process.env).filter(([name]) => {
      if (process.env.RECORD === "true" && name === "OPENAI_API_KEY") return true
      if (
        /^(?:AWS|AZURE|GOOGLE|GCP|GCLOUD|VERTEX|OPENAI|ANTHROPIC|GEMINI|XAI|CLOUDFLARE|CF_AIG|SNOWFLAKE|AICORE|GITLAB|NPM_CONFIG)_/i.test(
          name,
        )
      )
        return false
      return !/(?:^|_)(?:API_KEY|AUTHORIZATION|TOKEN|SECRET|PASSWORD|CREDENTIALS?)$/i.test(name)
    }),
  )
  return {
    ...env,
    HOME: home,
    REDCODE_TEST_HOME: home,
    OPENCODE_TEST_HOME: home,
    XDG_CONFIG_HOME: path.join(home, ".config"),
    XDG_DATA_HOME: path.join(home, ".local", "share"),
    XDG_CACHE_HOME: path.join(home, ".cache"),
    XDG_STATE_HOME: path.join(home, ".local", "state"),
    OPENCODE_CONFIG_DIR: path.join(home, ".config", "opencode"),
    OPENCODE_CONFIG: undefined,
    OPENCODE_CONFIG_CONTENT: undefined,
    OPENCODE_CLI_CONFIG_CONTENT: undefined,
    OPENCODE_DB: undefined,
    REDCODE_DB: undefined,
    REDCODE_NO_BROWSER: "1",
    REDCODE_REASONING: "single",
    NPM_CONFIG_AUDIT: "false",
    TMPDIR: temp,
    ...(process.platform === "win32" ? { USERPROFILE: home, TMP: temp, TEMP: temp } : {}),
  }
}
