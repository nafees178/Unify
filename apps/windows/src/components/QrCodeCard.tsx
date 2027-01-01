import { useEffect, useState } from "react";
import { Check, Copy, QrCode, RefreshCw } from "lucide-react";
import QRCode from "qrcode";

import { toFriendlyError } from "../lib/errorCopy";

interface QrCodeCardProps {
  getQrBootstrap: () => Promise<string | null>;
}

export function QrCodeCard({ getQrBootstrap }: QrCodeCardProps) {
  const [dataUrl, setDataUrl] = useState<string | null>(null);
  const [payload, setPayload] = useState<string | null>(null);
  const [endpoint, setEndpoint] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  const loadQr = async () => {
    setError(null);
    try {
      const json = await getQrBootstrap();
      if (!json) {
        setError("Open inside Unify Desktop to generate a pairing QR code.");
        return;
      }
      setPayload(json);
      try {
        const parsed = JSON.parse(json) as { host?: string; port?: number };
        if (parsed.host && parsed.port) setEndpoint(`${parsed.host}:${parsed.port}`);
      } catch {
        setEndpoint(null);
      }
      // Generous quiet zone (margin: 3) + crisp 240px size makes phone cameras decode monitor QRs reliably.
      const url = await QRCode.toDataURL(json, {
        width: 280,
        margin: 3,
        errorCorrectionLevel: "M",
        color: { dark: "#000000", light: "#ffffff" },
      });
      setDataUrl(url);
    } catch (e) {
      setError(toFriendlyError(e).description);
    }
  };

  useEffect(() => {
    void loadQr();
  }, []);

  const handleCopy = async (text: string) => {
    await navigator.clipboard.writeText(text).catch(() => {});
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1800);
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", alignItems: "center", gap: 12, padding: 6 }}>
      {dataUrl ? (
        <div style={{ background: "#ffffff", padding: 14, borderRadius: 14, boxShadow: "var(--shadow-sm)" }}>
          <img src={dataUrl} alt="Unify pairing QR code" width={236} height={236} style={{ display: "block" }} />
        </div>
      ) : (
        <div
          style={{
            width: 236,
            height: 236,
            borderRadius: 14,
            border: "1px dashed var(--border)",
            display: "grid",
            placeItems: "center",
            color: "var(--text-muted)",
            background: "var(--sidebar)",
          }}
        >
          <QrCode size={42} strokeWidth={1.5} />
        </div>
      )}
      {endpoint && (
        <div style={{ fontSize: 13, fontFamily: "ui-monospace, Consolas, monospace", color: "var(--text-secondary)" }}>
          Endpoint: <strong style={{ color: "var(--text)" }}>{endpoint}</strong>
        </div>
      )}
      {error && <div className="alert warn" style={{ width: "100%" }}>{error}</div>}
      <div style={{ display: "flex", gap: 8, flexWrap: "wrap", justifyContent: "center" }}>
        <button type="button" className="btn btn-sm" onClick={() => void loadQr()}>
          <RefreshCw size={13} /> Refresh code
        </button>
        {endpoint && (
          <button type="button" className="btn btn-sm btn-ghost" onClick={() => void handleCopy(endpoint)}>
            {copied ? <Check size={13} /> : <Copy size={13} />}
            {copied ? "Copied" : "Copy address"}
          </button>
        )}
        {payload && !endpoint && (
          <button type="button" className="btn btn-sm btn-ghost" onClick={() => void handleCopy(payload)}>
            {copied ? <Check size={13} /> : <Copy size={13} />}
            {copied ? "Copied" : "Copy payload"}
          </button>
        )}
      </div>
    </div>
  );
}
