import { Button, Glass } from "glisse";
import { X } from "lucide-react";

import type { PodsSnapshot } from "../types/pods";
import { BatteryCapsule } from "./BatteryCapsule";
import { HeadphoneArtwork } from "./HeadphoneArtwork";

interface PopupCardProps {
  snapshot: PodsSnapshot;
  progressRatio?: number;
  connected?: boolean;
  connectionBusy?: boolean;
  onToggleConnect?: () => void;
  onDismiss?: () => void;
  onMouseEnter?: () => void;
  onMouseLeave?: () => void;
}

export function PopupCard({
  snapshot,
  progressRatio,
  connected = false,
  connectionBusy = false,
  onToggleConnect,
  onDismiss,
  onMouseEnter,
  onMouseLeave,
}: PopupCardProps) {
  return (
    <div className="window-viewport">
      <div
        className="window-shell"
        onMouseEnter={onMouseEnter}
        onMouseLeave={onMouseLeave}
      >
        <div
          className="ambient-orb"
          style={{
            background: `radial-gradient(circle at 28% 24%, ${snapshot.accentHex}88 0%, transparent 56%), radial-gradient(circle at 80% 78%, #34C75944 0%, transparent 52%)`,
          }}
        />

        <Glass variant="clear" className="glass-surface">
          <div className="popup-inner">
            <div className="popup-header">
              <div className="popup-title-group">
                <span className={`live-dot ${snapshot.isLive ? "" : "stale"}`} />
                <span className="popup-title">{snapshot.modelName}</span>
              </div>
              <div className="popup-header-actions">
                {onToggleConnect && (
                  <Button
                    variant={connected ? "glass" : "filled"}
                    size="sm"
                    loading={connectionBusy}
                    onClick={onToggleConnect}
                  >
                    {connected ? "断开" : "连接"}
                  </Button>
                )}
                {onDismiss && (
                  <Button
                    variant="glass"
                    size="sm"
                    icon={<X size={13} />}
                    aria-label="关闭弹窗"
                    onClick={onDismiss}
                  />
                )}
              </div>
            </div>

            <div className="artwork-stage">
              <HeadphoneArtwork
                category={snapshot.category}
                accentHex={snapshot.accentHex}
              />
            </div>

            {snapshot.isSingleUnit ? (
              <div className="capsules-grid single">
                <BatteryCapsule label="耳机电量" badge="🎧" reading={snapshot.left} />
              </div>
            ) : (
              <div className="capsules-grid">
                <BatteryCapsule label="左耳" badge="L" reading={snapshot.left} />
                <BatteryCapsule label="右耳" badge="R" reading={snapshot.right} />
                <BatteryCapsule
                  label="充电盒"
                  badge="盒"
                  reading={snapshot.case}
                  cached={Boolean(snapshot.caseCached)}
                />
              </div>
            )}

            {typeof progressRatio === "number" && (
              <div className="popup-progress-track" aria-hidden="true">
                <div
                  className="popup-progress-fill"
                  style={{
                    width: `${Math.max(0, Math.min(100, progressRatio * 100))}%`,
                    background: snapshot.accentHex,
                  }}
                />
              </div>
            )}
          </div>
        </Glass>
      </div>
    </div>
  );
}
