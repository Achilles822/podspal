import { Button, Glass } from "glisse";
import { X } from "lucide-react";

import { getMessages } from "../lib/i18n";
import type { AppLanguage, PodsSnapshot } from "../types/pods";
import { BatteryCapsule } from "./BatteryCapsule";
import { HeadphoneArtwork } from "./HeadphoneArtwork";

interface PopupCardProps {
  snapshot: PodsSnapshot;
  language?: AppLanguage;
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
  language = "zh-CN",
  progressRatio,
  connected = false,
  connectionBusy = false,
  onToggleConnect,
  onDismiss,
  onMouseEnter,
  onMouseLeave,
}: PopupCardProps) {
  const t = getMessages(language);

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
                    {connected ? t.disconnect : t.connect}
                  </Button>
                )}
                {onDismiss && (
                  <Button
                    variant="glass"
                    size="sm"
                    icon={<X size={13} />}
                    aria-label={t.dismissPopup}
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
                <BatteryCapsule
                  label={t.headphoneBattery}
                  badge="🎧"
                  reading={snapshot.left}
                  language={language}
                />
              </div>
            ) : (
              <div className="capsules-grid">
                <BatteryCapsule
                  label={t.leftEar}
                  badge="L"
                  reading={snapshot.left}
                  language={language}
                />
                <BatteryCapsule
                  label={t.rightEar}
                  badge="R"
                  reading={snapshot.right}
                  language={language}
                />
                <BatteryCapsule
                  label={t.chargingCase}
                  badge={t.caseBadge}
                  reading={snapshot.case}
                  cached={Boolean(snapshot.caseCached)}
                  language={language}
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
