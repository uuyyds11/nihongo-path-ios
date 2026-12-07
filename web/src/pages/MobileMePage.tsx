import React, { useEffect, useState } from "react";
import QRCode from "qrcode";
import { RefreshCw, Download, Upload, Smartphone, CheckCircle2, Wifi } from "lucide-react";
import { apiGet, apiPost, isTauriNative, useCachedApi } from "@/lib/api";
import { MobileCard } from "@/components/MobileUI";

export const MobileMePage: React.FC = () => {
  const nativeMode = isTauriNative();
  const { data: netInfo } = useCachedApi("/network-info");
  const { data: pathData, reload: reloadPath } = useCachedApi("/learning-path");
  const { data: libData } = useCachedApi("/library");

  const [qrDataUrl, setQrDataUrl] = useState<string>("");
  const [pcHost, setPcHost] = useState<string>(
    () => localStorage.getItem("nihongo_pc_sync_host") || "http://192.168.227.157:3081"
  );
  const [syncing, setSyncing] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);

  const recommendedUrl = netInfo?.recommendedUrl || "";
  const currentLevel = pathData?.preference?.currentLevel || "n5";
  const courses: any[] = libData?.courses || [];

  useEffect(() => {
    if (nativeMode || !recommendedUrl.startsWith("http")) return;
    QRCode.toDataURL(recommendedUrl, {
      width: 200,
      margin: 1,
      color: { dark: "#080807", light: "#ffffff" },
    })
      .then(setQrDataUrl)
      .catch(() => {});
  }, [recommendedUrl, nativeMode]);

  const handleWirelessSync = async () => {
    setSyncing(true);
    try {
      if (!nativeMode) {
        const res = await apiPost("/sync/win");
        setMsg(res.message || "已与桌面端完成双向合并！");
      } else {
        // Pure offline Tauri iOS App syncing wirelessly with PC over Wi-Fi!
        const cleanHost = pcHost.trim().replace(/\/+$/, "");
        localStorage.setItem("nihongo_pc_sync_host", cleanHost);

        // 1. Pull remote bundle from PC & merge locally into iPhone SQLite
        const remoteRes = await fetch(`${cleanHost}/api/backup/export`);
        if (!remoteRes.ok) throw new Error("无法连接电脑端服务");
        const remoteBundle = await remoteRes.json();
        await apiPost("/sync/bundle", remoteBundle);

        // 2. Push merged iPhone bundle back to PC
        const localBundle = await apiGet("/sync/bundle", true);
        await fetch(`${cleanHost}/api/backup/import`, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(localBundle),
        });

        setMsg("无线双向同步成功！iPhone 与电脑端记忆队列已对齐。");
      }
    } catch (e: any) {
      setMsg(`同步提示：请确认电脑已启动服务且与 iPhone 同处一个 Wi-Fi（${e?.message || ""}）`);
    } finally {
      setSyncing(false);
    }
  };

  const switchLevel = async (lvl: string) => {
    await apiPost("/learning-path", { level: lvl, startMode: "manual" });
    setMsg(`已切换主修等级为 ${lvl.toUpperCase()}！`);
    await reloadPath();
  };

  const exportBackup = async () => {
    const data = await apiGet("/backup/export", true);
    const blob = new Blob([JSON.stringify(data, null, 2)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `nihongo-ios-backup-${new Date().toISOString().slice(0, 10)}.json`;
    a.click();
    URL.revokeObjectURL(url);
    setMsg("已导出本地学习备份 JSON！");
  };

  return (
    <>
      {msg && (
        <div className="flex items-center gap-2 rounded-2xl bg-emerald-50 px-4 py-3 text-xs font-bold text-emerald-900">
          <CheckCircle2 className="size-4 shrink-0 text-emerald-600" />
          <span>{msg}</span>
        </div>
      )}

      {/* Runtime Engine Badge & Wireless Sync Card */}
      <MobileCard>
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-2">
            <Smartphone className="size-4 text-red-600" />
            <h2 className="text-sm font-extrabold text-stone-950">
              {nativeMode ? "Tauri v2 纯离线原生模式" : "多端无线同步与扫码连接"}
            </h2>
          </div>
          <span
            className={`rounded-full px-2.5 py-0.5 text-[10px] font-bold ${
              nativeMode ? "bg-emerald-50 text-emerald-700" : "bg-stone-100 text-stone-600"
            }`}
          >
            {nativeMode ? "断网可用 · 内嵌 SQLite" : "局域网 PWA 模式"}
          </span>
        </div>

        {nativeMode ? (
          <div className="mt-3 grid gap-2.5">
            <p className="text-xs text-stone-500">
              地铁/飞行模式下刷题自动保存在手机本地 SQLite；回到 Wi-Fi 后填入电脑地址即可双向合并进度：
            </p>
            <div className="flex items-center gap-2 rounded-2xl bg-stone-100 px-3.5 py-2">
              <Wifi className="size-4 shrink-0 text-stone-400" />
              <input
                type="url"
                value={pcHost}
                onChange={(e) => setPcHost(e.target.value)}
                placeholder="http://192.168.x.x:3081"
                className="w-full bg-transparent text-[15px] font-medium text-stone-900 outline-none"
              />
            </div>
          </div>
        ) : (
          qrDataUrl && (
            <div className="my-3 flex flex-col items-center rounded-2xl bg-stone-50 p-3.5">
              <img
                src={qrDataUrl}
                alt="iPhone 扫码访问二维码"
                className="size-40 rounded-xl shadow-xs ring-1 ring-black/5"
              />
              <code className="mt-2 rounded-lg bg-white px-2.5 py-1 text-xs font-bold text-red-600 ring-1 ring-black/5">
                {recommendedUrl}
              </code>
            </div>
          )
        )}

        <button
          type="button"
          disabled={syncing}
          onClick={handleWirelessSync}
          className="mt-3 flex min-h-11 w-full items-center justify-center gap-2 rounded-2xl bg-stone-950 text-xs font-extrabold text-white active:scale-98 disabled:opacity-50"
        >
          <RefreshCw className={`size-3.5 ${syncing ? "animate-spin" : ""}`} />
          <span>一键与 Windows 桌面版双向合并进度</span>
        </button>
      </MobileCard>

      {/* Level Switcher */}
      <MobileCard>
        <h2 className="text-sm font-extrabold text-stone-950">切换当前主修等级</h2>
        <div className="mt-2.5 grid grid-cols-3 gap-2">
          {["kana", "n5", "n4", "n3", "n2", "n1"].map((lvl) => (
            <button
              key={lvl}
              type="button"
              onClick={() => switchLevel(lvl)}
              className={`min-h-11 rounded-2xl text-xs font-extrabold uppercase transition ${
                currentLevel === lvl
                  ? "bg-red-600 text-white shadow-xs"
                  : "bg-stone-100 text-stone-700"
              }`}
            >
              {lvl === "kana" ? "五十音" : lvl}
            </button>
          ))}
        </div>
      </MobileCard>

      {/* Compact Curriculum Overview */}
      <MobileCard>
        <h2 className="text-sm font-extrabold text-stone-950">N5–N1 课程主题概览</h2>
        <div className="mt-2.5 grid gap-2">
          {courses.map((c: any) => (
            <div key={c.course.id} className="rounded-2xl bg-stone-50 p-3">
              <p className="text-xs font-extrabold text-stone-950">
                {c.course.title} · {c.course.description}
              </p>
              <div className="mt-1.5 flex flex-wrap gap-1.5">
                {(c.topics || []).map((tp: any) => (
                  <span
                    key={tp.topic.id}
                    className="rounded-lg bg-white px-2 py-1 text-[11px] font-medium text-stone-600 ring-1 ring-black/5"
                  >
                    {tp.topic.title} ({tp.itemCount}项)
                  </span>
                ))}
              </div>
            </div>
          ))}
        </div>
      </MobileCard>

      {/* Backup Export / Import */}
      <MobileCard>
        <h2 className="text-sm font-extrabold text-stone-950">离线数据备份与恢复</h2>
        <div className="mt-2.5 grid grid-cols-2 gap-2">
          <button
            type="button"
            onClick={exportBackup}
            className="inline-flex min-h-11 items-center justify-center gap-1.5 rounded-2xl bg-stone-100 text-xs font-bold text-stone-800"
          >
            <Download className="size-3.5" />
            <span>导出 JSON</span>
          </button>
          <label className="inline-flex min-h-11 cursor-pointer items-center justify-center gap-1.5 rounded-2xl bg-stone-100 text-xs font-bold text-stone-800">
            <Upload className="size-3.5" />
            <span>恢复 JSON</span>
            <input
              type="file"
              accept=".json"
              className="hidden"
              onChange={async (e) => {
                const file = e.target.files?.[0];
                if (!file) return;
                const parsed = JSON.parse(await file.text());
                const r = await apiPost("/backup/import", parsed);
                setMsg(`已恢复 ${r.importedRecords} 条记录！`);
              }}
            />
          </label>
        </div>
      </MobileCard>
    </>
  );
};
