import React, { useRef, useState } from "react";
import { Link } from "react-router-dom";
import { CheckCircle2, XCircle, ArrowRight, RotateCcw } from "lucide-react";
import { apiPost, useCachedApi } from "@/lib/api";
import { MobileCard, MobileInput, MobileAudioBtn } from "@/components/MobileUI";

export const MobileTodayPage: React.FC = () => {
  const { data, loading, reload, setData } = useCachedApi("/session/today");
  const [inputVal, setInputVal] = useState("");
  const [feedback, setFeedback] = useState<any | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const startMsRef = useRef<number>(Date.now());

  if (loading && !data) {
    return <MobileCard><p className="py-8 text-center text-xs text-stone-400">正在生成今日卡片队列...</p></MobileCard>;
  }

  const session = data?.session;
  const tasks: any[] = data?.tasks || [];
  const goalMinutes = data?.goal?.targetMinutes ?? 15;
  const currentTask = tasks.find((t) => t.status !== "completed");
  const completedCount = tasks.filter((t) => t.status === "completed").length;

  const submitAnswer = async (ans: string) => {
    if (!currentTask || submitting || !ans.trim()) return;
    setSubmitting(true);
    try {
      const elapsed = Date.now() - startMsRef.current;
      const res = await apiPost("/session/answer", {
        sessionId: session.id,
        taskId: currentTask.id,
        submittedAnswer: ans.trim(),
        responseTimeMs: elapsed,
      });
      setFeedback(res.feedback);
      setData({ ...data, tasks: res.tasks });
    } finally {
      setSubmitting(false);
    }
  };

  const nextQuestion = async () => {
    setFeedback(null);
    setInputVal("");
    startMsRef.current = Date.now();
    const stillPending = (data?.tasks || []).some((t: any) => t.status !== "completed");
    if (!stillPending && session?.status !== "completed") {
      const done = await apiPost("/session/complete", { sessionId: session.id });
      setData({
        ...data,
        session: { ...session, status: "completed", summary: done.summary },
      });
    }
  };

  const prompt = currentTask?.prompt || {};
  const options: any[] = prompt.options || prompt.choices || [];
  const promptTitle =
    prompt.question ||
    prompt.prompt ||
    prompt.instruction ||
    prompt.sentence ||
    prompt.kanji ||
    prompt.hiragana ||
    currentTask?.knowledgeItemId;

  return (
    <>
      {/* Compact Session Progress Header */}
      <div className="flex items-center justify-between rounded-2xl bg-stone-950 px-4 py-3 text-white">
        <div>
          <p className="text-[10px] font-bold text-red-300 uppercase">
            主修 {(session?.currentLevel || "n5").toUpperCase()} · 今日闭环
          </p>
          <p className="text-sm font-extrabold tabular-nums">
            进度 {completedCount} / {tasks.length}
          </p>
        </div>
        <div className="flex gap-1">
          {[10, 15, 20].map((m) => (
            <button
              key={m}
              type="button"
              onClick={async () => {
                await apiPost("/session/goal", { targetMinutes: m });
                await reload();
              }}
              className={`rounded-full px-2.5 py-1 text-[11px] font-bold ${
                goalMinutes === m ? "bg-red-600 text-white" : "bg-white/10 text-stone-300"
              }`}
            >
              {m}m
            </button>
          ))}
        </div>
      </div>

      {session?.status === "completed" || !currentTask ? (
        <MobileCard className="py-8 text-center">
          <CheckCircle2 className="mx-auto size-12 text-emerald-500" />
          <h2 className="mt-3 text-xl font-extrabold text-stone-950">今日学习任务达成！</h2>
          <p className="mt-1 text-xs text-stone-500">
            共完成 {session?.summary?.totalAnswered ?? tasks.length} 题 · 正确率{" "}
            <strong className="text-stone-950">{session?.summary?.accuracyPercent ?? 100}%</strong>
          </p>
          <div className="mt-5 grid gap-2">
            <Link
              to="/drills"
              className="flex min-h-12 items-center justify-center rounded-2xl bg-red-600 text-sm font-bold text-white active:scale-98"
            >
              继续加练动词活用变形 →
            </Link>
            <Link
              to="/"
              className="flex min-h-11 items-center justify-center rounded-2xl bg-stone-100 text-xs font-bold text-stone-700"
            >
              返回首页
            </Link>
          </div>
        </MobileCard>
      ) : (
        <MobileCard className="flex flex-col justify-between">
          <div>
            <div className="flex items-center justify-between">
              <span className="rounded-full bg-stone-100 px-2.5 py-1 text-[11px] font-bold text-stone-600">
                {currentTask.segment === "mistake_retry"
                  ? "错题重测"
                  : currentTask.segment === "due_review"
                    ? "FSRS 到期卡"
                    : "新课推进"}
              </span>
              {prompt.audioKey && (
                <MobileAudioBtn
                  audioUrl={`/audio/kana/${prompt.audioKey}.mp3`}
                  fallbackText={String(promptTitle || "")}
                  label="听发音"
                />
              )}
            </div>

            <div className="my-5 rounded-2xl bg-stone-50 p-5 text-center ring-1 ring-black/[0.04]">
              {prompt.context && (
                <p className="mb-1.5 text-xs text-stone-500">{prompt.context}</p>
              )}
              <h2 className="text-2xl font-extrabold leading-snug text-stone-950" lang="ja">
                {promptTitle}
              </h2>
              {prompt.hint && (
                <p className="mt-2 text-xs text-stone-400">提示：{prompt.hint}</p>
              )}
            </div>
          </div>

          {/* Thumb-Reachable Bottom Action Area */}
          {!feedback ? (
            <div>
              {options.length > 0 ? (
                <div className="grid gap-2.5">
                  {options.map((opt: any, idx: number) => {
                    const val =
                      typeof opt === "string"
                        ? opt
                        : opt.id ?? opt.value ?? opt.label ?? String(idx);
                    const label =
                      typeof opt === "string"
                        ? opt
                        : opt.label ?? opt.text ?? opt.value ?? val;
                    return (
                      <button
                        key={idx}
                        type="button"
                        disabled={submitting}
                        onClick={() => submitAnswer(String(val))}
                        className="flex min-h-13 w-full items-center justify-between rounded-2xl bg-stone-100 px-4 py-3 text-left text-[16px] font-bold text-stone-900 ring-1 ring-black/5 transition active:scale-[0.98] active:bg-stone-950 active:text-white"
                        lang="ja"
                      >
                        <span>{label}</span>
                        <span className="text-xs text-stone-400">{idx + 1}</span>
                      </button>
                    );
                  })}
                </div>
              ) : (
                <div className="grid gap-2.5">
                  <MobileInput
                    value={inputVal}
                    onChange={setInputVal}
                    onSubmit={submitAnswer}
                    placeholder="用手机日语键盘输入，或点右侧切罗马音..."
                  />
                  <button
                    type="button"
                    disabled={submitting || !inputVal.trim()}
                    onClick={() => submitAnswer(inputVal)}
                    className="min-h-12 w-full rounded-2xl bg-red-600 text-sm font-extrabold text-white shadow-sm active:scale-[0.98] disabled:opacity-40"
                  >
                    确认提交
                  </button>
                </div>
              )}
            </div>
          ) : (
            <div
              className={`rounded-2xl p-4 ring-1 ${
                feedback.isCorrect
                  ? "bg-emerald-50 text-emerald-950 ring-emerald-600/20"
                  : "bg-red-50 text-red-950 ring-red-600/20"
              }`}
            >
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-1.5 text-sm font-extrabold">
                  {feedback.isCorrect ? (
                    <CheckCircle2 className="size-5 text-emerald-600" />
                  ) : (
                    <XCircle className="size-5 text-red-600" />
                  )}
                  <span lang="ja">
                    {feedback.isCorrect
                      ? `正确！${feedback.scheduledDays} 天后再复习`
                      : `正确答案：${feedback.expectedAnswer}`}
                  </span>
                </div>
                {feedback.willRetryLater && (
                  <span className="inline-flex items-center gap-1 rounded-full bg-white px-2 py-0.5 text-[10px] font-bold text-red-700">
                    <RotateCcw className="size-3" />
                    稍后重测
                  </span>
                )}
              </div>

              {currentTask.explanation && (
                <p className="mt-2 rounded-xl bg-white/85 p-2.5 text-xs leading-relaxed text-stone-700">
                  <strong>{currentTask.explanation.title}：</strong>
                  {currentTask.explanation.summary}
                </p>
              )}

              <button
                type="button"
                onClick={nextQuestion}
                className="mt-3 flex min-h-12 w-full items-center justify-center gap-1.5 rounded-2xl bg-stone-950 text-sm font-extrabold text-white active:scale-[0.98]"
              >
                <span>下一题</span>
                <ArrowRight className="size-4" />
              </button>
            </div>
          )}
        </MobileCard>
      )}
    </>
  );
};
