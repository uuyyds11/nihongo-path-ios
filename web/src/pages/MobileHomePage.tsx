import React from "react";
import { Link, useNavigate } from "react-router-dom";
import { ArrowRight, Sparkles, CheckCircle2, Flame } from "lucide-react";
import { apiPost, useCachedApi } from "@/lib/api";
import { MobileCard } from "@/components/MobileUI";

export const MobileHomePage: React.FC = () => {
  const { data, loading, reload } = useCachedApi("/dashboard");
  const navigate = useNavigate();

  const quickStart = async (level: string) => {
    await apiPost("/learning-path", { level, startMode: level === "kana" ? "zero" : "manual" });
    await reload();
    navigate("/today");
  };

  if (loading && !data) {
    return <MobileCard><p className="py-6 text-center text-xs text-stone-400">正在同步今日学习台...</p></MobileCard>;
  }

  const d = data || {};
  const forecast: any[] = d.forecast || [];
  const route: any[] = d.route || [];
  const heatmap: any[] = (d.heatmap || []).slice(-56); // Compact 8 weeks on iPhone screen

  return (
    <>
      {/* Obsidian iOS Hero Card */}
      <section className="rounded-[28px] bg-[#080807] p-5 text-white shadow-[0_18px_42px_rgba(8,8,7,0.22)]">
        <div className="flex items-center justify-between">
          <span className="rounded-full bg-red-600/20 px-2.5 py-0.5 text-[11px] font-bold text-red-300">
            每日随身闭环
          </span>
          <span className="inline-flex items-center gap-1 text-xs font-bold text-amber-300">
            <Flame className="size-3.5" />
            连续 {d.streak ?? 0} 天
          </span>
        </div>

        <h1 className="mt-3 text-xl font-extrabold tracking-tight">
          碎片时间，每天稳扎稳打推进一课
        </h1>
        <p className="mt-1 text-xs leading-relaxed text-stone-300">
          到期 FSRS 复习 {d.dueReviewCount ?? 0} 项 · 五十音 {d.completedKanaCount ?? 0}/{d.totalKanaCount ?? 71} · 采词 {d.savedVocabCount ?? 0} 个
        </p>

        <Link
          to="/today"
          className="mt-4 flex min-h-12 w-full items-center justify-center gap-2 rounded-2xl bg-red-600 text-sm font-extrabold text-white shadow-[0_10px_24px_rgba(220,38,38,0.34)] active:scale-[0.98]"
        >
          <Sparkles className="size-4" />
          <span>开始今日学习（{d.goalMinutes ?? 15} 分钟）</span>
          <ArrowRight className="size-4" />
        </Link>

        <div className="mt-4 grid grid-cols-3 gap-2">
          <div className="rounded-2xl bg-white/[0.07] px-3 py-2.5">
            <p className="text-[10px] text-stone-400">FSRS 待复习</p>
            <p className="mt-0.5 text-lg font-extrabold tabular-nums">{d.dueReviewCount ?? 0}</p>
          </div>
          <div className="rounded-2xl bg-white/[0.07] px-3 py-2.5">
            <p className="text-[10px] text-stone-400">已掌握知识点</p>
            <p className="mt-0.5 text-lg font-extrabold tabular-nums">{d.masteredItemsCount ?? 0}</p>
          </div>
          <div className="rounded-2xl bg-white/[0.07] px-3 py-2.5">
            <p className="text-[10px] text-stone-400">生词挖掘本</p>
            <p className="mt-0.5 text-lg font-extrabold tabular-nums">{d.savedVocabCount ?? 0}</p>
          </div>
        </div>
      </section>

      {/* First-time Onboarding Banner */}
      {!d.learningPreference && (
        <MobileCard>
          <p className="text-xs font-bold text-red-600">首次使用 · 选择你的起点</p>
          <p className="mt-1 text-xs text-stone-500">随时可在「我的」页无损切换其他 JLPT 等级</p>
          <div className="mt-3 grid grid-cols-2 gap-2">
            <button
              type="button"
              onClick={() => quickStart("kana")}
              className="min-h-11 rounded-2xl bg-stone-950 text-xs font-bold text-white active:scale-95"
            >
              零基础五十音起步
            </button>
            <button
              type="button"
              onClick={() => quickStart("n5")}
              className="min-h-11 rounded-2xl bg-red-600 text-xs font-bold text-white active:scale-95"
            >
              从 N5 日常入门起步
            </button>
          </div>
        </MobileCard>
      )}

      {/* Quick Shortcuts Grid */}
      <div className="grid grid-cols-2 gap-2.5">
        <Link
          to="/drills?tab=conjugation"
          className="rounded-[22px] bg-white p-3.5 shadow-2xs ring-1 ring-black/[0.04] active:scale-[0.98]"
        >
          <span className="rounded-full bg-red-50 px-2 py-0.5 text-[10px] font-bold text-red-700">
            高频特训
          </span>
          <p className="mt-2 text-sm font-extrabold text-stone-950">动词活用变形</p>
          <p className="mt-0.5 text-[11px] text-stone-500">ます/て/ない/可能形秒反应</p>
        </Link>
        <Link
          to="/immerse?tab=reading"
          className="rounded-[22px] bg-white p-3.5 shadow-2xs ring-1 ring-black/[0.04] active:scale-[0.98]"
        >
          <span className="rounded-full bg-amber-50 px-2 py-0.5 text-[10px] font-bold text-amber-800">
            点词即查
          </span>
          <p className="mt-2 text-sm font-extrabold text-stone-950">沉浸分级阅读</p>
          <p className="mt-0.5 text-[11px] text-stone-500">底部抽屉看声调一键入库</p>
        </Link>
        <Link
          to="/drills?tab=cloze"
          className="rounded-[22px] bg-white p-3.5 shadow-2xs ring-1 ring-black/[0.04] active:scale-[0.98]"
        >
          <span className="rounded-full bg-stone-100 px-2 py-0.5 text-[10px] font-bold text-stone-700">
            主动回忆
          </span>
          <p className="mt-2 text-sm font-extrabold text-stone-950">语法语境填空</p>
          <p className="mt-0.5 text-[11px] text-stone-500">N5–N1 接续与近似辨析</p>
        </Link>
        <Link
          to="/immerse?tab=listening"
          className="rounded-[22px] bg-white p-3.5 shadow-2xs ring-1 ring-black/[0.04] active:scale-[0.98]"
        >
          <span className="rounded-full bg-emerald-50 px-2 py-0.5 text-[10px] font-bold text-emerald-700">
            离线缓存
          </span>
          <p className="mt-2 text-sm font-extrabold text-stone-950">Echo 精听循环</p>
          <p className="mt-0.5 text-[11px] text-stone-500">常慢双速 + 逐句听写评分</p>
        </Link>
      </div>

      {/* 7-Day Forecast + Compact 8-Week Heatmap */}
      <MobileCard>
        <div className="flex items-center justify-between">
          <h2 className="text-sm font-extrabold text-stone-950">未来 7 天复习负载</h2>
          <span className="text-[11px] text-stone-400">FSRS 智能排期</span>
        </div>
        <div className="mt-3 grid grid-cols-7 gap-1.5">
          {forecast.map((f: any, idx: number) => {
            const max = Math.max(5, ...forecast.map((x: any) => x.dueCount));
            const hPct = Math.max(10, Math.round((f.dueCount / max) * 100));
            return (
              <div key={f.date} className="flex flex-col items-center gap-1">
                <span className="text-[11px] font-bold tabular-nums text-stone-700">
                  {f.dueCount}
                </span>
                <div className="flex h-16 w-full items-end rounded-xl bg-stone-100 p-1">
                  <div
                    style={{ height: `${hPct}%` }}
                    className={`w-full rounded-md ${idx === 0 ? "bg-red-600" : "bg-stone-800"}`}
                  />
                </div>
                <span className="text-[10px] text-stone-500">{f.label}</span>
              </div>
            );
          })}
        </div>

        <div className="mt-4 border-t border-stone-100 pt-3">
          <div className="mb-2 flex items-center justify-between text-[11px] text-stone-500">
            <span className="font-bold text-stone-800">近 8 周打卡热力图</span>
            <span>坚持每日微习惯</span>
          </div>
          <div className="grid grid-flow-col grid-rows-7 gap-1">
            {heatmap.map((day: any) => (
              <div
                key={day.date}
                className={`h-3 rounded-[3px] ${
                  day.count <= 0
                    ? "bg-stone-100"
                    : day.count <= 4
                      ? "bg-red-200"
                      : day.count <= 12
                        ? "bg-red-400"
                        : "bg-red-600"
                }`}
              />
            ))}
          </div>
        </div>
      </MobileCard>

      {/* Stage Route Progress */}
      <MobileCard>
        <div className="flex items-center justify-between">
          <h2 className="text-sm font-extrabold text-stone-950">学习路线进度</h2>
          <Link to="/me" className="text-xs font-bold text-red-600">
            切换等级 →
          </Link>
        </div>
        <div className="mt-3 grid gap-2">
          {route.map((st: any) => {
            const pct = st.total > 0 ? Math.min(100, Math.round((st.completed / st.total) * 100)) : 0;
            const cur = st.status === "current";
            return (
              <div
                key={st.code}
                className={`rounded-2xl p-3 ${
                  cur ? "bg-stone-950 text-white" : "bg-stone-50 text-stone-900"
                }`}
              >
                <div className="flex items-center justify-between text-xs font-bold">
                  <span>{st.title}</span>
                  {st.status === "completed" ? (
                    <CheckCircle2 className="size-4 text-emerald-500" />
                  ) : (
                    <span className="tabular-nums opacity-75">
                      {st.completed}/{st.total} ({pct}%)
                    </span>
                  )}
                </div>
                <div className={`mt-1.5 h-1.5 overflow-hidden rounded-full ${cur ? "bg-white/15" : "bg-stone-200"}`}>
                  <div style={{ width: `${pct}%` }} className="h-full rounded-full bg-red-600" />
                </div>
              </div>
            );
          })}
        </div>
      </MobileCard>
    </>
  );
};
