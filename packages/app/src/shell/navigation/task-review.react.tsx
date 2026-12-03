/** @jsxImportSource react */
import { useEffect, useState } from "react"
import { Button } from "@reddb-io/design-system/base/Button"
import { Badge } from "@reddb-io/design-system/base/Badge"
import type { AnswerPage, AnswerRef, ReviewRow } from "@opencode/client/promise"
import type { SharedLanguage } from "@/runtime/react/language"

const groups = ["current", "previous", "differences", "verification"] as const
type ReadAnswer = (ref: AnswerRef, signal: AbortSignal, cursor?: string) => Promise<AnswerPage>

export function TaskReview(props: {
  rows: ReviewRow[]
  language: SharedLanguage
  readAnswer: ReadAnswer
  issue?: string
}) {
  const { t } = props.language
  if (!props.rows.length) return null
  return (
    <section aria-label={t("agentTasks.attempts")}>
      <h4 className="text-13-medium">{t("agentTasks.attempts")}</h4>
      {groups.map((group) => {
        const items = props.rows.filter((row) => row.group === group)
        if (!items.length)
          return group === "differences" && props.rows.filter((row) => row.group === "current").length > 1 ? (
            <p key={group} className="my-2 text-caption text-ink-muted">
              {t("agentTasks.noDifferences")}
            </p>
          ) : null
        return (
          <div key={group} className="mt-2">
            <h5 className="text-caption text-ink-muted">{t(`agentTasks.review.${group}`)}</h5>
            {items.map((row) => (
              <article key={row.id} className="min-w-0 border-s border-v2-border-border-base ps-2 py-1">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="break-all text-13-medium">{row.name}</span>
                  {row.state && <Badge>{t(`agentTasks.status.${row.state}`)}</Badge>}
                </div>
                {row.group === "differences" || row.group === "verification"
                  ? row.details.map((line, index) => (
                      <p key={index} className="whitespace-pre-wrap break-words text-caption">
                        {line}
                      </p>
                    ))
                  : row.details[0] && (
                      <p className="truncate text-caption text-ink-muted" title={row.details[0]}>
                        {row.details[0]}
                      </p>
                    )}
                {row.answer && (
                  <Answer
                    key={row.answer.messageID}
                    target={row.answer}
                    language={props.language}
                    read={props.readAnswer}
                  />
                )}
              </article>
            ))}
          </div>
        )
      })}
      {props.issue && (
        <p className="mt-2 text-caption" role="status">
          {props.issue}
        </p>
      )}
    </section>
  )
}

function Answer(props: { target: AnswerRef; language: SharedLanguage; read: ReadAnswer }) {
  const { t } = props.language
  const [open, setOpen] = useState(false)
  const [pages, setPages] = useState<Array<string | undefined>>([undefined])
  const [reply, setReply] = useState<AnswerPage>()
  const [error, setError] = useState("")
  const [attempt, retry] = useState(0)
  const { sessionID, messageID, requestID, archive } = props.target
  const cursor = pages.at(-1)
  useEffect(() => {
    if (!open) return
    const controller = new AbortController()
    setReply(undefined)
    setError("")
    props.read({ sessionID, messageID, requestID, archive }, controller.signal, cursor).then(
      (page) => {
        if (!controller.signal.aborted) setReply(page)
      },
      (failure) => {
        if (!controller.signal.aborted) setError(String(failure))
      },
    )
    return () => controller.abort()
  }, [open, sessionID, messageID, requestID, archive, cursor, attempt, props.read])
  return (
    <>
      <Button
        variant="ghost"
        aria-expanded={open}
        onClick={() => {
          setOpen(!open)
          setPages([undefined])
        }}
      >
        {t(open ? "agentTasks.closeAnswer" : "agentTasks.openAnswer")}
      </Button>
      {open &&
        (error ? (
          <div role="alert">
            {error}{" "}
            <Button variant="ghost" onClick={() => retry(attempt + 1)}>
              {t("common.retry")}
            </Button>
          </div>
        ) : reply ? (
          <div>
            <p className="text-caption text-ink-muted">
              {t(`agentTasks.source.${reply.source}`)} · {messageID}
            </p>
            <pre className="max-h-64 overflow-auto whitespace-pre-wrap break-words">
              {reply.text || t("agentTasks.noAnswerText")}
            </pre>
            {pages.length > 1 && (
              <Button variant="ghost" onClick={() => setPages(pages.slice(0, -1))}>
                {t("agentTasks.previousPage")}
              </Button>
            )}
            {reply.next && (
              <Button variant="ghost" onClick={() => setPages([...pages, reply.next])}>
                {t("agentTasks.nextPage")}
              </Button>
            )}
          </div>
        ) : (
          <p role="status">{t("agentTasks.loadingAnswer")}</p>
        ))}
    </>
  )
}
