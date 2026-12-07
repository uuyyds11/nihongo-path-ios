import React, { useEffect, useState } from "react";
import { NavLink, useNavigate } from "react-router-dom";
import {
  Home,
  Sparkles,
  Zap,
  BookOpen,
  User,
  Search,
  RefreshCw,
  Share,
  PlusSquare,
} from "lucide-react";
import { apiGet, apiPost } from "@/lib/api";
import { BottomSheet, isStandalonePwa } from "@/components/MobileUI";
import { PitchAccentBadge } from "@/components/PitchAccentBadge";

const TABS = [
  { to: "/", label: "首页", icon: Home, end: true },
  { to: "/today", label: "今日", icon: Sparkles },
  { to: "/drills", label: "特训", icon: Zap },
  { to: "/immerse", label: "沉浸", icon: BookOpen },
  { to: "/me", label: "我的", icon: User },
];

export const MobileShell: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const [searchOpen, setSearchOpen] = useState(false);
  const [installOpen, setInstallOpen] = useState(false);
  const [syncToast, setSyncToast] = useState<string | null>(null);
  const [syncing, setSyncing] = useState(false);
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<any[]>([]);
  const [standalone, setStandalone] = useState(false);
  const navigate = useNavigate();

  useEffect(() => {
    setStandalone(isStandalonePwa());
  }, []);

  useEffect(() => {
    if (!query.trim()) {
      setResults([]);
      return;
    }
    const timer = setTimeout(async () => {
      try {
        const res = await apiGet(`/search?q=${encodeURIComponent(query.trim())}`, true);
        setResults(res.results || []);
      } catch {
        setResults([]);
      }
    }, 100);
    return () => clearTimeout(timer);
  }, [query]);

  const handleSyncWin = async () => {
    setSyncing(true);
    try {
      const res = await apiPost("/sync/win");
      setSyncToast(res.message || "同步成功");
      setTimeout(() => setSyncToast(null), 3000);
    } catch {
      setSyncToast("同步失败，请确认连接正常");
      setTimeout(() => setSyncToast(null), 3000);
    } finally {
      setSyncing(false);
    }
  };

  return (
    <div className="mx-auto min-h-dvh max-w-lg bg-[#f5f5f7] pb-[calc(4.75rem+env(safe-area-inset-bottom))]">
      {/* iOS Frosted Glass Sticky Top Bar */}
      <header className="sticky top-0 z-30 border-b border-black/[0.06] bg-white/88 px-4 pt-[calc(0.6rem+env(safe-area-inset-top))] pb-2.5 backdrop-blur-xl">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2.5">
            <span className="grid size-8 place-items-center rounded-[11px] bg-red-600 text-sm font-bold text-white shadow-[0_6px_16px_rgba(220,38,38,0.28)]">
              日
            </span>
            <div className="leading-tight">
              <span className="block text-sm font-extrabold tracking-tight text-stone-950">
                Nihongo Path
              </span>
              <span className="block text-[10px] font-semibold text-stone-400">
                iOS 随身学习端
              </span>
            </div>
          </div>

          <div className="flex items-center gap-1.5">
            {!standalone && (
              <button
                type="button"
                onClick={() => setInstallOpen(true)}
                className="inline-flex min-h-8 items-center gap-1 rounded-full bg-red-50 px-2.5 text-[11px] font-bold text-red-700 active:scale-95"
              >
                <PlusSquare className="size-3.5" />
                <span>加到主屏</span>
              </button>
            )}
            <button
              type="button"
              onClick={handleSyncWin}
              disabled={syncing}
              title="与电脑桌面端双向同步进度"
              className="grid size-9 place-items-center rounded-full bg-stone-100 text-stone-700 active:scale-95"
            >
              <RefreshCw className={`size-4 ${syncing ? "animate-spin text-red-600" : ""}`} />
            </button>
            <button
              type="button"
              onClick={() => setSearchOpen(true)}
              aria-label="词典速查"
              className="grid size-9 place-items-center rounded-full bg-stone-100 text-stone-700 active:scale-95"
            >
              <Search className="size-4" />
            </button>
          </div>
        </div>

        {syncToast && (
          <div className="mt-2 rounded-xl bg-stone-950 px-3 py-1.5 text-center text-xs font-semibold text-white">
            {syncToast}
          </div>
        )}
      </header>

      {/* Main Mobile Scroll Content */}
      <main className="grid gap-3.5 px-3.5 pt-3.5">{children}</main>

      {/* iOS Bottom 5-Tab Bar */}
      <nav
        aria-label="底部主导航"
        className="fixed inset-x-0 bottom-0 z-40 border-t border-black/[0.08] bg-white/92 backdrop-blur-xl pb-[env(safe-area-inset-bottom)]"
      >
        <div className="mx-auto grid max-w-lg grid-cols-5 px-1 pt-1.5 pb-1">
          {TABS.map((t) => {
            const Icon = t.icon;
            return (
              <NavLink
                key={t.to}
                to={t.to}
                end={t.end}
                className={({ isActive }) =>
                  `flex flex-col items-center justify-center gap-0.5 py-1 text-[11px] font-bold transition active:scale-95 ${
                    isActive ? "text-red-600" : "text-stone-400"
                  }`
                }
              >
                <Icon className="size-5" />
                <span>{t.label}</span>
              </NavLink>
            );
          })}
        </div>
      </nav>

      {/* Search Bottom Sheet */}
      <BottomSheet
        open={searchOpen}
        onClose={() => setSearchOpen(false)}
        title="词典 · 声调 · 汉字 · 语法速查"
      >
        <input
          type="text"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="输入日语、假名或中文词义..."
          autoFocus
          className="min-h-11 w-full rounded-2xl bg-stone-100 px-4 text-[16px] font-medium outline-none focus:bg-white focus:ring-2 focus:ring-red-600/30"
        />
        <div className="mt-3 grid gap-2">
          {results.length === 0 ? (
            <p className="py-6 text-center text-xs text-stone-400">
              {query.trim() ? "未找到匹配词条" : "即输即查全库高低声调与 N5–N1 语法"}
            </p>
          ) : (
            results.map((r, idx) => (
              <button
                key={idx}
                type="button"
                onClick={() => {
                  setSearchOpen(false);
                  navigate(
                    r.kind === "kanji"
                      ? "/drills?tab=kanji"
                      : r.kind === "grammar"
                        ? "/drills?tab=cloze"
                        : "/immerse"
                  );
                }}
                className="flex w-full items-center justify-between gap-2 rounded-2xl bg-stone-50 p-3 text-left ring-1 ring-black/5"
              >
                <div>
                  <div className="flex items-center gap-1.5">
                    <span className="rounded bg-stone-900 px-1.5 py-0.5 text-[10px] font-bold text-white">
                      {r.level || r.kind}
                    </span>
                    <span className="text-base font-bold text-stone-950" lang="ja">
                      {r.title}
                    </span>
                  </div>
                  <p className="mt-0.5 text-xs text-stone-600">{r.subtitle}</p>
                </div>
                {typeof r.accent === "number" && r.reading && (
                  <PitchAccentBadge reading={r.reading} accent={r.accent} compact showLabel={false} />
                )}
              </button>
            ))
          )}
        </div>
      </BottomSheet>

      {/* iOS Add to Home Screen Guide Sheet */}
      <BottomSheet
        open={installOpen}
        onClose={() => setInstallOpen(false)}
        title="安装到 iPhone 主屏幕（全屏 App 体验）"
      >
        <div className="grid gap-3 text-sm text-stone-700">
          <div className="flex items-start gap-3 rounded-2xl bg-stone-50 p-3.5">
            <span className="grid size-7 shrink-0 place-items-center rounded-full bg-red-600 text-xs font-bold text-white">
              1
            </span>
            <div>
              <p className="font-bold text-stone-950">使用 iPhone 自带 Safari 浏览器打开本页</p>
              <p className="mt-0.5 text-xs text-stone-500">
                点击 Safari 底部工具栏正中间的「分享」图标{" "}
                <Share className="inline size-3.5 text-blue-600" />
              </p>
            </div>
          </div>
          <div className="flex items-start gap-3 rounded-2xl bg-stone-50 p-3.5">
            <span className="grid size-7 shrink-0 place-items-center rounded-full bg-red-600 text-xs font-bold text-white">
              2
            </span>
            <div>
              <p className="font-bold text-stone-950">上滑菜单选择「添加到主屏幕」</p>
              <p className="mt-0.5 text-xs text-stone-500">
                点击右上角「添加」，桌面上即可生成红色「日」字专属图标，点开即为无地址栏全屏原生级体验，且自动缓存音频省流量！
              </p>
            </div>
          </div>
        </div>
      </BottomSheet>
    </div>
  );
};
