import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { PopupCard } from "./PopupCard";
import type { PodsSnapshot } from "../types/pods";

const sampleAirPodsPro: PodsSnapshot = {
  modelId: 0x2420,
  modelName: "AirPods Pro 2 (USB-C)",
  category: "air-pods-pro",
  isSingleUnit: false,
  left: { level: 90, charging: true },
  right: { level: 20, charging: false },
  case: { level: 80, charging: false },
  lidOpen: true,
  lidCounter: 3,
  accentHex: "#5AC8FA",
  rssi: -50,
  lastSeenMs: 1_000,
  isLive: true,
};

describe("PopupCard", () => {
  it("renders model name, three battery capsules, connect button, and dismiss button", () => {
    const onDismiss = vi.fn();
    const onToggleConnect = vi.fn();
    render(
      <PopupCard
        snapshot={sampleAirPodsPro}
        progressRatio={0.6}
        connected={false}
        onToggleConnect={onToggleConnect}
        onDismiss={onDismiss}
      />
    );

    expect(screen.getByText("AirPods Pro 2 (USB-C)")).toBeInTheDocument();
    expect(screen.getByText("90%")).toBeInTheDocument();
    expect(screen.getByText("20%")).toBeInTheDocument();
    expect(screen.getByText("80%")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "连接" }));
    expect(onToggleConnect).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole("button", { name: "关闭弹窗" }));
    expect(onDismiss).toHaveBeenCalledTimes(1);
  });

  it("switches action button label to 断开 when already connected", () => {
    const onToggleConnect = vi.fn();
    render(
      <PopupCard
        snapshot={sampleAirPodsPro}
        connected={true}
        onToggleConnect={onToggleConnect}
      />
    );

    fireEvent.click(screen.getByRole("button", { name: "断开" }));
    expect(onToggleConnect).toHaveBeenCalledTimes(1);
  });

  it("renders single battery capsule for AirPods Max", () => {
    const maxSnap: PodsSnapshot = {
      ...sampleAirPodsPro,
      modelId: 0x1f20,
      modelName: "AirPods Max (USB-C)",
      category: "air-pods-max",
      isSingleUnit: true,
      left: { level: 70, charging: false },
      right: { level: null, charging: false },
      case: { level: null, charging: false },
    };

    render(<PopupCard snapshot={maxSnap} />);

    expect(screen.getByText("AirPods Max (USB-C)")).toBeInTheDocument();
    expect(screen.getByText("耳机电量")).toBeInTheDocument();
    expect(screen.getByText("70%")).toBeInTheDocument();
    expect(screen.queryByText("充电盒")).not.toBeInTheDocument();
  });

  it("renders universal brand-neutral artwork and battery for third-party headphones", () => {
    const sonySnap: PodsSnapshot = {
      ...sampleAirPodsPro,
      mac: "112233445566",
      modelId: 0,
      modelName: "WH-1000XM5",
      category: "generic-over-ear",
      isSingleUnit: true,
      left: { level: 85, charging: false },
      right: { level: null, charging: false },
      case: { level: null, charging: false },
      rssi: 0,
    };

    render(<PopupCard snapshot={sonySnap} connected={true} />);

    expect(screen.getByText("WH-1000XM5")).toBeInTheDocument();
    expect(screen.getByText("85%")).toBeInTheDocument();
    expect(screen.getByLabelText("Bluetooth Over-Ear Headphones")).toBeInTheDocument();
  });

  it("marks remembered charging-case battery with accessible cached label", () => {
    const cachedCaseSnap: PodsSnapshot = {
      ...sampleAirPodsPro,
      case: { level: 50, charging: false },
      caseCached: true,
    };

    render(<PopupCard snapshot={cachedCaseSnap} />);

    expect(screen.getByLabelText("充电盒 上次记录电量 50%")).toBeInTheDocument();
    expect(screen.getByText("50%")).toBeInTheDocument();
  });

  it("renders English labels when language is set to en", () => {
    render(
      <PopupCard
        snapshot={sampleAirPodsPro}
        language="en"
        connected={false}
        onToggleConnect={vi.fn()}
        onDismiss={vi.fn()}
      />
    );

    expect(screen.getByText("Left")).toBeInTheDocument();
    expect(screen.getByText("Right")).toBeInTheDocument();
    expect(screen.getByText("Case")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Connect" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Dismiss popup" })).toBeInTheDocument();
  });
});
