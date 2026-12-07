import React, { useState } from "react";
import { useSearchParams } from "react-router-dom";
import { BookmarkPlus, Languages, Plus, Trash2, CheckCircle2 } from "lucide-react";
import { apiDelete, apiPost, useCachedApi } from "@/lib/api";
import {
  MobileCard,
  SegmentedControl,
  BottomSheet,
  MobileAudioBtn,
  MobileInput,
} from "@/components/MobileUI";
import { PitchAccentBadge } from "@/components/PitchAccentBadge";

export const MobileImmersePage: React.FC = () => {
  const [searchParams, setSearchParams] = useSearchParams();
  const tab = searchParams.get("tab") || "reading";

  return (
    <>
      <SegmentedControl
        value={tab}
        onChange={(id) => setSearchParams({ tab: id }, { replace: true })}
        options={[
          { id: "reading", label: "分级阅读" },
          { id: "vocab", label: "采词本" },
          { id: "listening", label: "精听循环" },
          { id: "output", label: "造句输出" },
        ]}
      />

      {tab === "reading" && <MobileReaderView />}
      {tab === "vocab" && <MobileVocabView />}
      {tab === "listening" && <MobileListeningView />}
      {tab === "output" && <MobileOutputView />}
    </>
  );
};

const MobileReaderView: React.FC = () => {
  const { data: docsData, reload: reloadDocs } = useCachedApi("/reading/documents");
  const [docId, setDocId] = useState("reading-n5-cafe");
  const { data: ws, reload: reloadWs } = useCachedApi(`/reading/documents/${docId}`);

  const [furigana, setFurigana] = useState<"all" | "saved" | "off">("all");
  const [showTrans, setShowTrans] = useState(true);
  const [pickedToken, setPickedToken] = useState<any | null>(null);
  const [importOpen, setImportOpen] = useState(false);
  const [title, setTitle] = useState("");
  const [body, setBody] = useState("");
  const [toast, setToast] = useState<string | null>(null);

  const docs: any[] = docsData?.documents || [];
  const sentences: any[] = ws?.sentences || [];
  const savedSet = new Set<string>(ws?.savedSurfaces || []);
  const hasKanji = (s: string) => /[\u4e00-\u9fff]/.test(s);

  return (
    <>
      {/* Horizontal Article Strip */}
      <div className="no-scrollbar flex items-center gap-2 overflow-x-auto">
        {docs.map((d: any) => (
          <button
            key={d.id}
            type="button"
            onClick={() => setDocId(d.id)}
            className={`shrink-0 rounded-2xl px-3.5 py-2 text-xs font-bold transition ${
              d.id === docId
                ? "bg-stone-950 text-white shadow-xs"
                : "bg-white text-stone-700 ring-1 ring-black/5"
            }`}
            lang="ja"
          >
            <span className="mr-1 uppercase text-red-500">{d.level}</span>
            {d.title}
          </button>
        ))}
        <button
          type="button"
          onClick={() => setImportOpen(true)}
          className="inline-flex shrink-0 items-center gap-1 rounded-2xl bg-red-50 px-3 py-2 text-xs font-bold text-red-700"
        >
          <Plus className="size-3.5" />
          粘贴日文
        </button>
      </div>

      <MobileCard>
        <div className="flex items-center justify-between border-b border-stone-100 pb-3">
          <div className="flex gap-1">
            {(
              [
                ["all", "全振假名"],
                ["saved", "仅生词"],
                ["off", "无假名"],
              ] as const
            ).map(([k, label]) => (
              <button
                key={k}
                type="button"
                onClick={() => setFurigana(k)}
                className={`rounded-full px-2.5 py-1 text-[11px] font-bold ${
                  furigana === k ? "bg-stone-950 text-white" : "bg-stone-100 text-stone-600"
                }`}
              >
                {label}
              </button>
            ))}
          </div>
          <button
            type="button"
            onClick={() => setShowTrans((v) => !v)}
            className="inline-flex items-center gap-1 rounded-full bg-red-50 px-2.5 py-1 text-[11px] font-bold text-red-700"
          >
            <Languages className="size-3" />
            <span>{showTrans ? "藏译文" : "看译文"}</span>
          </button>
        </div>

        {toast && (
          <p className="mt-2.5 flex items-center gap-1 rounded-xl bg-emerald-50 px-3 py-2 text-xs font-bold text-emerald-800">
            <CheckCircle2 className="size-3.5" />
            {toast}
          </p>
        )}

        <p className="mt-2.5 text-[11px] text-stone-400">
          轻点文中任意日语词，底部即弹出声调折线与采词卡
        </p>

        <div className="mt-3 grid gap-3.5">
          {sentences.map((sent: any, si: number) => (
            <div key={si} className="rounded-2xl bg-stone-50 p-3.5">
              <div className="flex flex-wrap items-baseline gap-y-2.5 text-[18px] leading-loose text-stone-950" lang="ja">
                {(sent.tokens || []).map((tok: any, ti: number) => {
                  const clickable = /[一-龯ぁ-んァ-ヶ]/.test(tok.surface);
                  if (!clickable) return <span key={ti}>{tok.surface}</span>;
                  const saved = savedSet.has(tok.surface);
                  const showRuby =
                    tok.reading &&
                    hasKanji(tok.surface) &&
                    (furigana === "all" || (furigana === "saved" && saved));

                  return (
                    <button
                      key={ti}
                      type="button"
                      onClick={() => setPickedToken({ ...tok, contextSentence: sent.japanese })}
                      className={`rounded-lg px-0.5 transition active:bg-red-100 ${
                        saved
                          ? "bg-amber-100/80 underline decoration-amber-500 decoration-2 underline-offset-4"
                          : tok.meaning
                            ? "underline decoration-stone-300 underline-offset-4"
                            : ""
                      }`}
                    >
                      {showRuby ? (
                        <ruby>
                          {tok.surface}
                          <rt>{tok.reading}</rt>
                        </ruby>
                      ) : (
                        tok.surface
                      )}
                    </button>
                  );
                })}
              </div>
              <div className="mt-2 flex items-center justify-between gap-2">
                {showTrans && sent.translation ? (
                  <p className="text-xs text-stone-500">{sent.translation}</p>
                ) : (
                  <span />
                )}
                <MobileAudioBtn fallbackText={sent.japanese} label="朗读" />
              </div>
            </div>
          ))}
        </div>
      </MobileCard>

      {/* iOS Native-Style Word Lookup Bottom Sheet */}
      <BottomSheet
        open={Boolean(pickedToken)}
        onClose={() => setPickedToken(null)}
        title="点词声调与一键采词"
      >
        {pickedToken && (
          <div className="grid gap-3.5">
            <div className="flex items-center justify-between rounded-2xl bg-stone-50 p-4">
              <div>
                <div className="flex items-center gap-2">
                  <span className="text-2xl font-extrabold text-stone-950" lang="ja">
                    {pickedToken.surface}
                  </span>
                  {pickedToken.level && (
                    <span className="rounded bg-stone-900 px-1.5 py-0.5 text-[10px] font-bold text-white">
                      {pickedToken.level}
                    </span>
                  )}
                </div>
                {pickedToken.reading && (
                  <p className="mt-0.5 text-sm font-bold text-red-700" lang="ja">
                    {pickedToken.reading}
                  </p>
                )}
              </div>
              {typeof pickedToken.accent === "number" && pickedToken.reading && (
                <PitchAccentBadge reading={pickedToken.reading} accent={pickedToken.accent} compact />
              )}
            </div>

            <p className="text-sm text-stone-700">
              <strong>释义：</strong>
              {pickedToken.meaning || "自定义阅读生词，可一键加入 FSRS 记忆本"}
            </p>

            <div className="grid grid-cols-[auto_1fr] gap-2.5">
              <MobileAudioBtn fallbackText={pickedToken.surface} label="单词发音" />
              <button
                type="button"
                onClick={async () => {
                  await apiPost("/reading/saved-items", {
                    documentId: docId,
                    itemType: "word",
                    surface: pickedToken.surface,
                    reading: pickedToken.reading || "",
                    pitchAccent: pickedToken.accent,
                    meaning: pickedToken.meaning || "阅读采词",
                    contextSentence: pickedToken.contextSentence || "",
                  });
                  setToast(`已将「${pickedToken.surface}」加入 FSRS 采词本！`);
                  setPickedToken(null);
                  await reloadWs();
                }}
                className="flex min-h-12 items-center justify-center gap-1.5 rounded-2xl bg-red-600 text-sm font-extrabold text-white active:scale-98"
              >
                <BookmarkPlus className="size-4" />
                <span>一键采词加入 FSRS</span>
              </button>
            </div>
          </div>
        )}
      </BottomSheet>

      {/* Paste Custom Article Sheet */}
      <BottomSheet
        open={importOpen}
        onClose={() => setImportOpen(false)}
        title="导入自定义日语短文"
      >
        <div className="grid gap-3">
          <input
            type="text"
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            placeholder="输入短文标题..."
            className="min-h-11 rounded-2xl bg-stone-100 px-4 text-[16px] outline-none"
          />
          <textarea
            rows={5}
            value={body}
            onChange={(e) => setBody(e.target.value)}
            placeholder="粘贴日文句子或歌词，自动分词匹配假名与声调..."
            lang="ja"
            className="rounded-2xl bg-stone-100 p-3.5 text-[16px] outline-none"
          />
          <button
            type="button"
            onClick={async () => {
              if (!title.trim() || !body.trim()) return;
              const r = await apiPost("/reading/documents", { title, body, level: "n4" });
              setTitle("");
              setBody("");
              setImportOpen(false);
              await reloadDocs();
              setDocId(r.id);
            }}
            className="min-h-12 rounded-2xl bg-red-600 text-sm font-extrabold text-white"
          >
            开始阅读解析
          </button>
        </div>
      </BottomSheet>
    </>
  );
};

const MobileVocabView: React.FC = () => {
  const { data, reload } = useCachedApi("/reading/saved-items");
  const items: any[] = data?.items || [];

  return (
    <MobileCard>
      <h2 className="text-sm font-extrabold text-stone-950">
        个人阅读采词本（共 {items.length} 词）
      </h2>
      {items.length === 0 ? (
        <p className="py-8 text-center text-xs text-stone-400">
          在「分级阅读」中轻点词语即可一键采入生词本
        </p>
      ) : (
        <div className="mt-3 grid gap-2.5">
          {items.map((it: any) => (
            <div key={it.id} className="rounded-2xl bg-stone-50 p-3.5">
              <div className="flex items-center justify-between">
                <div>
                  <span className="text-lg font-extrabold text-stone-950" lang="ja">
                    {it.surface}
                  </span>
                  <span className="ml-2 text-xs text-red-700" lang="ja">
                    {it.reading}
                  </span>
                  <p className="text-xs text-stone-600">{it.meaning}</p>
                </div>
                <div className="flex items-center gap-1.5">
                  <MobileAudioBtn fallbackText={it.surface} label="音" />
                  <button
                    type="button"
                    onClick={async () => {
                      await apiDelete(`/reading/saved-items/${it.id}`);
                      await reload();
                    }}
                    className="grid size-9 place-items-center rounded-full bg-white text-stone-400"
                  >
                    <Trash2 className="size-4" />
                  </button>
                </div>
              </div>
            </div>
          ))}
        </div>
      )}
    </MobileCard>
  );
};

const MobileListeningView: React.FC = () => {
  const { data } = useCachedApi("/listening");
  const [trackId, setTrackId] = useState("listening-introduction-exchange");
  const { data: ws } = useCachedApi(`/listening/${trackId}`);
  const [input, setInput] = useState("");
  const [scoreRes, setScoreRes] = useState<any | null>(null);

  const tracks: any[] = data?.tracks || [];
  const track = ws?.track;
  const firstSent = track?.sentences?.[0] || track?.transcript || "";

  return (
    <>
      <div className="no-scrollbar flex gap-2 overflow-x-auto">
        {tracks.map((t: any) => (
          <button
            key={t.knowledgeItemId}
            type="button"
            onClick={() => {
              setTrackId(t.knowledgeItemId);
              setScoreRes(null);
              setInput("");
            }}
            className={`shrink-0 rounded-2xl px-3.5 py-2 text-xs font-bold ${
              t.knowledgeItemId === trackId
                ? "bg-stone-950 text-white"
                : "bg-white text-stone-700 ring-1 ring-black/5"
            }`}
          >
            <span className="mr-1 uppercase text-red-500">{t.level}</span>
            {t.title}
          </button>
        ))}
      </div>

      {track && (
        <MobileCard>
          <span className="text-[11px] font-bold text-red-600 uppercase">
            {track.level} · Echo Loop 精听
          </span>
          <h3 className="mt-0.5 text-base font-extrabold text-stone-950">{track.title}</h3>
          <p className="mt-1 text-xs text-stone-500">{track.focus}</p>

          <div className="mt-3 flex gap-2">
            <MobileAudioBtn audioUrl={track.audioPath} fallbackText={track.transcript} label="常速 1.0x" />
            <MobileAudioBtn audioUrl={track.audioPath} fallbackText={track.transcript} slow label="慢速 0.72x" />
          </div>

          <div className="mt-4 grid gap-2.5 border-t border-stone-100 pt-3.5">
            <p className="text-xs font-bold text-stone-700">首句听写自检：</p>
            <MobileInput
              value={input}
              onChange={setInput}
              onSubmit={async (val) => {
                const r = await apiPost(`/listening/${track.knowledgeItemId}/dictation`, {
                  submitted: val,
                  sentenceText: firstSent,
                });
                setScoreRes(r);
              }}
              placeholder="听音频输入首句内容..."
            />
            <button
              type="button"
              onClick={async () => {
                if (!input.trim()) return;
                const r = await apiPost(`/listening/${track.knowledgeItemId}/dictation`, {
                  submitted: input,
                  sentenceText: firstSent,
                });
                setScoreRes(r);
              }}
              className="min-h-11 rounded-2xl bg-red-600 text-xs font-extrabold text-white"
            >
              计算听写吻合度
            </button>
            {scoreRes && (
              <div className="rounded-2xl bg-stone-50 p-3 text-xs">
                <p className="font-extrabold text-stone-950">吻合度：{scoreRes.scorePercent}%</p>
                <p className="mt-1 text-stone-600" lang="ja">
                  原文：{scoreRes.expected}
                </p>
              </div>
            )}
          </div>
        </MobileCard>
      )}
    </>
  );
};

const MobileOutputView: React.FC = () => {
  const { data } = useCachedApi("/output");
  const tasks: any[] = data?.tasks || [];
  const [idx, setIdx] = useState(0);
  const [draft, setDraft] = useState("");
  const [res, setRes] = useState<any | null>(null);
  const task = tasks[idx % Math.max(1, tasks.length)];

  if (!task) return null;

  return (
    <MobileCard>
      <div className="flex items-center justify-between">
        <span className="rounded bg-red-50 px-2 py-0.5 text-[10px] font-bold text-red-700 uppercase">
          {task.level} · {task.taskType}
        </span>
        <button
          type="button"
          onClick={() => {
            setIdx((i) => i + 1);
            setDraft("");
            setRes(null);
          }}
          className="text-xs font-bold text-stone-500"
        >
          换一题 →
        </button>
      </div>
      <h3 className="mt-2 text-base font-extrabold text-stone-950">{task.title}</h3>
      <p className="mt-1 text-xs text-stone-600">{task.prompt}</p>
      <div className="mt-2.5 flex flex-wrap gap-1.5">
        {(task.keywords || []).map((k: string, i: number) => (
          <span key={i} className="rounded-full bg-stone-100 px-2.5 py-0.5 text-[11px] font-bold" lang="ja">
            {k}
          </span>
        ))}
      </div>
      <textarea
        rows={3}
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        placeholder="用日语写出你的句子..."
        lang="ja"
        className="mt-3 w-full rounded-2xl bg-stone-100 p-3 text-[16px] outline-none"
      />
      <button
        type="button"
        disabled={!draft.trim()}
        onClick={async () => {
          const r = await apiPost(`/output/${task.id}/submit`, { submitted: draft });
          setRes(r);
        }}
        className="mt-2.5 min-h-11 w-full rounded-2xl bg-red-600 text-xs font-extrabold text-white disabled:opacity-40"
      >
        提交表达评估
      </button>
      {res && (
        <div className="mt-3 rounded-2xl bg-stone-50 p-3 text-xs">
          <p className="font-extrabold text-stone-950">得分：{res.score} 分</p>
          <p className="mt-1 text-stone-600" lang="ja">
            参考表达：{res.sampleAnswer}
          </p>
        </div>
      )}
    </MobileCard>
  );
};
