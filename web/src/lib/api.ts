import { useEffect, useState, useCallback } from "react";

const memoryCache = new Map<string, unknown>();

export function isTauriNative(): boolean {
  if (typeof window === "undefined") return false;
  return Boolean((window as any).__TAURI__?.core?.invoke || (window as any).__TAURI_INTERNALS__?.invoke);
}

async function tauriInvoke<T>(method: string, path: string, body?: unknown): Promise<T> {
  const invokeFn =
    (window as any).__TAURI__?.core?.invoke ??
    (window as any).__TAURI_INTERNALS__?.invoke;
  return (await invokeFn("nihongo_rpc", {
    method,
    path,
    body: body ?? null,
  })) as T;
}

export async function apiGet<T = any>(path: string, bypassCache = false): Promise<T> {
  if (!bypassCache && memoryCache.has(path)) {
    return memoryCache.get(path) as T;
  }

  const data = isTauriNative()
    ? await tauriInvoke<T>("GET", path)
    : await fetch(`/api${path}`).then(async (res) => {
        if (!res.ok) throw new Error(`API GET ${path} failed: ${res.status}`);
        return (await res.json()) as T;
      });

  memoryCache.set(path, data);
  return data;
}

export async function apiPost<T = any>(path: string, body?: unknown): Promise<T> {
  const data = isTauriNative()
    ? await tauriInvoke<T>("POST", path, body ?? {})
    : await fetch(`/api${path}`, {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "Idempotency-Key": crypto.randomUUID(),
        },
        body: body !== undefined ? JSON.stringify(body) : "{}",
      }).then(async (res) => {
        const json = await res.json();
        if (!res.ok) throw new Error(json?.error || `API POST ${path} failed`);
        return json as T;
      });

  invalidateCache();
  return data;
}

export async function apiDelete<T = any>(path: string): Promise<T> {
  const data = isTauriNative()
    ? await tauriInvoke<T>("DELETE", path)
    : await fetch(`/api${path}`, { method: "DELETE" }).then((r) => r.json());
  invalidateCache();
  return data as T;
}

export function invalidateCache(prefix?: string) {
  if (!prefix) {
    memoryCache.clear();
    return;
  }
  for (const key of Array.from(memoryCache.keys())) {
    if (key.startsWith(prefix)) memoryCache.delete(key);
  }
}

export function useCachedApi<T = any>(path: string) {
  const cached = memoryCache.get(path) as T | undefined;
  const [data, setData] = useState<T | undefined>(cached);
  const [loading, setLoading] = useState<boolean>(cached === undefined);
  const [error, setError] = useState<string | null>(null);

  const reload = useCallback(async () => {
    try {
      const fresh = await apiGet<T>(path, true);
      setData(fresh);
      setError(null);
    } catch (err: any) {
      setError(err?.message ?? "加载失败");
    } finally {
      setLoading(false);
    }
  }, [path]);

  useEffect(() => {
    const hit = memoryCache.get(path) as T | undefined;
    if (hit !== undefined) {
      setData(hit);
      setLoading(false);
    } else {
      setLoading(true);
    }
    void reload();
  }, [path, reload]);

  return { data, loading, error, reload, setData };
}
