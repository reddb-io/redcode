import { Option, Schema } from "effect"

/** What a notice means, so surfaces with their own copy can translate it; `message` stays the English fallback. */
export type NoticeCode = "unreachable" | "browserDisabled" | "alreadyOpen" | "pending" | "opened" | "launchFailed"

export interface Notice {
  readonly variant: "info" | "error"
  readonly message: string
  /** The review link, when the server gave one, so a surface can offer to open it by hand. */
  readonly url?: string
  /** The same review for another device on the network, when the server listens beyond loopback. */
  readonly network?: string
  /** What the notice means. */
  readonly code?: NoticeCode
  /** The variable forbidding browser launches, when `code` is `browserDisabled`. */
  readonly variable?: string
}

const Claim = Schema.Struct({
  outcome: Schema.Literals(["claimed", "connected", "pending"]),
  token: Schema.optional(Schema.Number),
  url: Schema.String,
  network: Schema.optional(Schema.String),
})
const Link = Schema.Struct({ url: Schema.String, network: Schema.optional(Schema.String) })

/**
 * The stable address of a Session's Design review on the server at `origin`. It carries no ticket and never
 * expires: the desktop app, a browser paired with `redcode pair` and a browser already signed in to this review open
 * it directly; any other browser gets a page that explains how to get in. `embed` asks for the simplified review
 * shown beside the session, without the conversation the session already shows.
 */
export function designReviewURL(
  origin: string,
  sessionID: string,
  options?: { readonly embed?: boolean; readonly canvas?: boolean },
) {
  const url = new URL(`/design/session/${encodeURIComponent(sessionID)}/review`, origin)
  if (options?.embed || options?.canvas) url.searchParams.set("embed", "1")
  if (options?.canvas) url.searchParams.set("canvas", "1")
  return url.toString()
}

/** Commands from the desktop chrome to the trusted review shell. The prototype remains sandboxed inside it. */
export type DesignCanvasAction =
  | "notes"
  | "settings"
  | "jobs"
  | "annotate"
  | "present"
  | "approve"
  | "device-ios"
  | "device-android"
  | "canvas-fit"
  | "canvas-actual"

export const DESIGN_CANVAS_EVENT = "redcode:design-canvas"
export const DESIGN_CANVAS_TITLE = "Design preview · Redcode"

function usePublicReviewOrigin<T extends { readonly url: string }>(link: T, endpoint: string, sessionID: string): T {
  const target = new URL(designReviewURL(endpoint, sessionID))
  if (target.protocol !== "https:") return link
  const signed = URL.parse(link.url)
  if (signed?.protocol !== "http:" || signed.pathname !== target.pathname) return link
  const ticket = signed.searchParams.get("ticket")
  if (!ticket) return link
  // The proxy can terminate HTTPS before Redcode signs the link. Keep the review grant on the origin used by this client.
  target.searchParams.set("ticket", ticket)
  return { ...link, url: target.toString() }
}

/** Read a signed review address, which any browser opens, without launching a browser. */
export async function getDesignReviewLink(input: {
  readonly sessionID: string
  readonly endpoint: { readonly url: string; readonly headers?: Record<string, string> }
  readonly fetch?: (url: URL, init?: RequestInit) => Promise<Response>
}) {
  return (input.fetch ?? fetch)(
    new URL(`/design/session/${encodeURIComponent(input.sessionID)}/link`, input.endpoint.url),
    { headers: input.endpoint.headers },
  )
    .then(async (response) =>
      response.ok ? Option.getOrUndefined(Schema.decodeUnknownOption(Link)(await response.json())) : undefined,
    )
    .then((link) => link && usePublicReviewOrigin(link, input.endpoint.url, input.sessionID))
    .catch(() => undefined)
}

/**
 * Opens a Session's Design review in a browser at most once per review, from any surface (TUI, CLI, web or
 * desktop app). The launch is claimed on the server, which counts connected review pages and sees every
 * client's claims: no duplicate tab, a publish right after a request opens no second one, and a launch that
 * opens no browser gives its claim back. `explicit` is the user's request; a publish (`explicit: false`)
 * stays quiet unless something failed. Returns the notice to show, if any; every notice carries the review
 * URL so the user can open it by hand. It never launches anything itself: `launch` does.
 */
export async function openDesignReview(input: {
  readonly sessionID: string
  readonly endpoint: { readonly url: string; readonly headers?: Record<string, string> }
  readonly explicit: boolean
  /** The variable forbidding browser launches (such as `REDCODE_NO_BROWSER`); nothing is claimed then. */
  readonly disabledBy?: string
  /** Opens the URL in a browser; rejects when none opened. */
  readonly launch: (url: string) => Promise<unknown>
  /** After a successful launch, return an info notice naming the network address when the review has one. */
  readonly reportOpened?: boolean
  readonly fetch?: (url: URL, init?: RequestInit) => Promise<Response>
}): Promise<Notice | undefined> {
  const request = input.fetch ?? fetch
  const root = `/design/session/${encodeURIComponent(input.sessionID)}`
  const post = (path: string, body: unknown) =>
    request(new URL(`${root}${path}`, input.endpoint.url), {
      method: "POST",
      headers: { ...input.endpoint.headers, "content-type": "application/json" },
      body: JSON.stringify(body),
    })
  const link = () => getDesignReviewLink(input)
  const unreachable: Notice = {
    variant: "error",
    code: "unreachable",
    message: "Could not ask the server for the Design review link.",
  }
  const notice = (
    variant: Notice["variant"],
    code: NoticeCode,
    message: string,
    review: { url: string; network?: string },
  ): Notice => ({
    variant,
    code,
    message: review.network ? `${message}\nOn another device: ${review.network}` : message,
    url: review.url,
    ...(review.network ? { network: review.network } : {}),
  })
  const failed = (review: { url: string; network?: string }) =>
    notice("error", "launchFailed", `Could not open a browser. Design review: ${review.url}`, review)
  const opened = (review: { url: string; network?: string }) =>
    input.reportOpened ? notice("info", "opened", `Design review: ${review.url}`, review) : undefined
  if (input.disabledBy) {
    const review = await link()
    return review
      ? {
          ...notice(
            "info",
            "browserDisabled",
            `Browser launch is disabled by ${input.disabledBy}. Design review: ${review.url}`,
            review,
          ),
          variable: input.disabledBy,
        }
      : unreachable
  }
  const claim = await post("/launch", { explicit: input.explicit })
    .then(async (response) =>
      response.ok ? Option.getOrUndefined(Schema.decodeUnknownOption(Claim)(await response.json())) : undefined,
    )
    .then((link) => link && usePublicReviewOrigin(link, input.endpoint.url, input.sessionID))
    .catch(() => undefined)
  if (!claim) {
    // A server without launch claims (or one refusing this client's claim) cannot count review pages;
    // open its plain link as before.
    const review = await link()
    if (!review) return unreachable
    return input.launch(review.url).then(
      () => opened(review),
      () => failed(review),
    )
  }
  if (claim.outcome === "connected")
    return input.explicit || input.reportOpened
      ? notice(
          "info",
          "alreadyOpen",
          `The Design review is already open in a browser tab; switch to it there. ${claim.url}`,
          claim,
        )
      : undefined
  if (claim.outcome === "pending")
    return input.explicit || input.reportOpened
      ? notice(
          "info",
          "pending",
          `A Design review tab was just requested, or a review page just closed; no new tab was opened. Design review: ${claim.url}`,
          claim,
        )
      : undefined
  if (
    await input.launch(claim.url).then(
      () => true,
      () => false,
    )
  )
    return opened(claim)
  if (claim.token !== undefined) await post("/launch/release", { token: claim.token }).catch(() => undefined)
  return failed(claim)
}
