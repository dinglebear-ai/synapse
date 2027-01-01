// @vitest-environment jsdom

import { act, StrictMode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import * as api from "@/lib/api";
import DashboardPage from "./page";

vi.mock("@/lib/api", async (importOriginal) => ({
  ...(await importOriginal<typeof api>()),
  getHealth: vi.fn(),
  getReady: vi.fn(),
  getStatus: vi.fn(),
  getCapabilities: vi.fn(),
  getActivity: vi.fn(),
}));

describe("mounted dashboard", () => {
  let container: HTMLDivElement;
  let root: Root;
  let mounted: boolean;

  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-01-01T00:00:00Z"));
    vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
    vi.resetAllMocks();
    vi.mocked(api.getHealth).mockResolvedValue({ data: { status: "ok" } });
    vi.mocked(api.getReady).mockResolvedValue({ data: { status: "ready" } });
    vi.mocked(api.getStatus).mockResolvedValue({ data: { status: "ok", server: "fixture" } });
    vi.mocked(api.getCapabilities).mockResolvedValue({
      data: { scopes: [], destructive_allowed: false },
    });
    vi.mocked(api.getActivity).mockResolvedValue({ data: { events: [] } });
    container = document.createElement("div");
    document.body.append(container);
    root = createRoot(container);
    mounted = true;
  });

  afterEach(async () => {
    if (mounted) await act(async () => root.unmount());
    container.remove();
    vi.unstubAllGlobals();
    vi.useRealTimers();
  });

  it("displays distinct readiness, stale status and recovery with observation timestamps", async () => {
    await act(async () => root.render(<DashboardPage />));
    const initialTime = new Date().toLocaleTimeString();
    expect(container.textContent).toContain("Reachable");
    expect(container.textContent).toContain("Host topology readiness: Ready");
    expect(container.textContent).toContain(`Last status: ${initialTime}`);

    vi.mocked(api.getReady).mockResolvedValue({ status: 503, error: "fixture" });
    vi.mocked(api.getStatus).mockResolvedValue({ status: 500, error: "fixture" });
    await act(async () => vi.advanceTimersByTimeAsync(10_000));
    expect(container.textContent).toContain("Reachable");
    expect(container.textContent).toContain("Host topology readiness: Not ready");
    expect(container.textContent).toContain("ok (stale)");
    expect(container.textContent).toContain(`Last status: ${initialTime}`);
    expect(container.textContent).toContain(`Ready checked: ${new Date().toLocaleTimeString()}`);

    vi.mocked(api.getReady).mockResolvedValue({ data: { status: "ready" } });
    vi.mocked(api.getStatus).mockResolvedValue({ data: { status: "ok", server: "recovered" } });
    await act(async () => vi.advanceTimersByTimeAsync(10_000));
    expect(container.textContent).toContain("recovered");
    expect(container.textContent).not.toContain("(stale)");
    expect(container.textContent).toContain(`Last status: ${new Date().toLocaleTimeString()}`);
  });

  it("ignores replaced and unmounted observations and stops polling", async () => {
    let settle: (value: api.ApiResponse<api.StatusResult>) => void = () => {};
    vi.mocked(api.getStatus).mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          settle = resolve;
        }),
    );
    let settleActivity: (value: api.ApiResponse<api.ActivityResult>) => void = () => {};
    vi.mocked(api.getActivity).mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          settleActivity = resolve;
        }),
    );
    await act(async () =>
      root.render(
        <StrictMode>
          <DashboardPage />
        </StrictMode>,
      ),
    );
    const oldSignal = vi.mocked(api.getStatus).mock.calls[0][0];
    expect(oldSignal?.aborted).toBe(true);
    await act(async () => settle({ data: { status: "old", server: "old-status" } }));
    expect(container.textContent).not.toContain("old-status");
    expect(container.textContent).toContain("fixture");
    expect(vi.mocked(api.getActivity).mock.calls[0][0]?.aborted).toBe(true);
    await act(async () => settleActivity({ data: { events: [] } }));
    expect(vi.mocked(api.getActivity)).toHaveBeenCalledTimes(2);
    await act(async () => vi.advanceTimersByTimeAsync(5_000));
    expect(vi.mocked(api.getActivity)).toHaveBeenCalledTimes(3);
    await act(async () => root.unmount());
    mounted = false;
    expect(vi.mocked(api.getStatus).mock.calls[1][0]?.aborted).toBe(true);
    expect(vi.getTimerCount()).toBe(0);
    const calls = vi.mocked(api.getStatus).mock.calls.length;
    await vi.advanceTimersByTimeAsync(30_000);
    expect(vi.mocked(api.getStatus)).toHaveBeenCalledTimes(calls);
  });
});
