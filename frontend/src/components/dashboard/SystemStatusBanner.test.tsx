// @vitest-environment jsdom
import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { SystemStatusBanner } from "./SystemStatusBanner";

afterEach(() => cleanup());

describe("SystemStatusBanner", () => {
  it("renders latency and check time and shows confirmation when Check status is clicked", async () => {
    const onRefresh = vi.fn().mockResolvedValue(undefined);
    render(
      <SystemStatusBanner
        health={{
          status: "ok",
          app: "DivYield",
          database: "ok",
          timestamp: "2026-12-18T12:00:00Z",
          latencyMs: 4,
        }}
        loading={false}
        onRefresh={onRefresh}
      />
    );

    expect(screen.getByText(/Local-first API \(4ms\)/)).toBeInTheDocument();
    expect(screen.getByText(/Checked /)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Check status/i }));
    expect(onRefresh).toHaveBeenCalledTimes(1);

    await waitFor(() => {
      expect(screen.getByRole("button", { name: /Checked/i })).toBeInTheDocument();
    });
  });
});
