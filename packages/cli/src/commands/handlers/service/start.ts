import { EOL } from "os"
import { Effect } from "effect"
import { Service } from "@opencode/client/effect/service"
import { Commands } from "../../commands"
import { Runtime } from "../../../framework/runtime"
import { ServiceConfig } from "../../../services/service-config"

export default Runtime.handler(
  Commands.commands.service.commands.start,
  Effect.fn("cli.service.start")(function* () {
    const options = yield* ServiceConfig.options()
    const startID = process.env.REDCODE_MANAGED_SERVICE_START_ID
    const transport = yield* Service.ensure({
      ...options,
      env: startID ? { ...options.env, REDCODE_MANAGED_SERVICE_START_ID: startID } : options.env,
    })
    process.stdout.write(transport.url + EOL)
  }),
)
