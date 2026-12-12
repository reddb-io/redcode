/** @jsxImportSource react */
import { useEffect, useState } from "react"
import { Button } from "@reddb-io/design-system/base/Button"
import { Badge } from "@reddb-io/design-system/base/Badge"
import { Disclosure } from "@reddb-io/design-system/base/Disclosure"
import type { AnswerPage, AnswerRef, ReviewRow } from "@opencode/client/promise"
import type { SharedLanguage } from "@/runtime/react/language"
import "./task-review.css"

const groups = ["verification", "current", "previous", "differences"] as const
type ReadAnswer = (ref: AnswerRef, signal: AbortSignal, cursor?: string) => Promise<AnswerPage>

function tone(state: ReviewRow["state"]) {
  switch (state) {
    case "accepted":
      return "success"
    case "failed":
      return "danger"
    case "running":
    case "pending":
      return "info"
    default:
      return "neutral"
  }
}

export function TaskReview(props: {
  rows: ReviewRow[]
  language: SharedLanguage
  readAnswer: ReadAnswer
  issue?: string
}) {
  const { t } = props.language
  if (!props.rows.length) return null
  return (
    <section className="task-review" aria-label={t("agentTasks.attempts")}>
      <h4>{t("agentTasks.attempts")}</h4>
      {groups.map((group) => {
        const items = props.rows.filter((row) => row.group === group)
        if (!items.length)
          return group === "differences" && props.rows.filter((row) => row.group === "current").length > 1 ? (
            <p className="task-review-note" key={group}>
              {t("agentTasks.noDifferences")}
            </p>
          ) : null
        return (
          <div className="task-review-group" key={group}>
            <h5>{t(`agentTasks.review.${group}`)}</h5>
            <div className="task-review-list">
              {items.map((row) => {
                const badge = row.state && <Badge tone={tone(row.state)}>{t(`agentTasks.status.${row.state}`)}</Badge>
                const proof = row.proof
                if (proof)
                  return (
                    <article key={row.id} className="task-review-check">
                      <div className="task-review-line">
                        <code>{row.name}</code>
                        {badge}
                      </div>
                      {proof.explanation && <p>{proof.explanation}</p>}
                      <Disclosure label={t("agentTasks.checkDetails")} className="task-review-disclosure">
                        <div className="task-review-meta">
                          {proof.exit != null && <span>{t("agentTasks.exitCode", { code: proof.exit })}</span>}
                          <code>{proof.reference}</code>
                        </div>
                        {proof.output && <pre>{proof.output}</pre>}
                      </Disclosure>
                    </article>
                  )
                const attempt = row.attempt
                if (attempt)
                  return (
                    <article key={row.id} className="task-review-attempt">
                      <div className="task-review-identity">
                        <div className="task-review-line">
                          <strong>
                            {attempt.driver === "claude"
                              ? "Claude"
                              : attempt.driver === "codex"
                                ? "Codex"
                                : attempt.driver === "antigravity"
                                  ? "Antigravity"
                                  : t("agentTasks.childAgent")}
                          </strong>
                          {badge}
                        </div>
                        {(items.length > 1 || !row.answer) && <code title={attempt.request}>{attempt.request}</code>}
                      </div>
                      {row.answer && (
                        <Answer
                          key={row.answer.messageID}
                          target={row.answer}
                          attempt={attempt}
                          language={props.language}
                          read={props.readAnswer}
                        />
                      )}
                    </article>
                  )
                return (
                  <article key={row.id} className="task-review-difference">
                    <strong>{row.name}</strong>
                    {row.details.map((line, index) => (
                      <p key={index}>{line}</p>
                    ))}
                  </article>
                )
              })}
            </div>
          </div>
        )
      })}
      {props.issue && (
        <p className="task-review-note" role="status">
          {props.issue}
        </p>
      )}
    </section>
  )
}

function Answer(props: {
  target: AnswerRef
  attempt: NonNullable<ReviewRow["attempt"]>
  language: SharedLanguage
  read: ReadAnswer
}) {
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
        size="sm"
        className="task-review-action"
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
          <div className="task-review-response" role="alert">
            {error}{" "}
            <Button variant="ghost" onClick={() => retry(attempt + 1)}>
              {t("common.retry")}
            </Button>
          </div>
        ) : reply ? (
          <div className="task-review-response">
            <p className="task-review-note">{t(`agentTasks.source.${reply.source}`)}</p>
            <pre>{reply.text || t("agentTasks.noAnswerText")}</pre>
            <Disclosure label={t("agentTasks.attemptDetails")} className="task-review-disclosure">
              <div className="task-review-meta">
                {[props.attempt.request, props.attempt.child, messageID].filter(Boolean).map((id, i) => (
                  <code key={i}>{id}</code>
                ))}
              </div>
            </Disclosure>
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
          <p className="task-review-response" role="status">
            {t("agentTasks.loadingAnswer")}
          </p>
        ))}
    </>
  )
}
