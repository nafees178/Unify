import { useEffect, useState } from "react";
import { Check, Copy, QrCode, RefreshCw } from "lucide-react";
import QRCode from "qrcode";

interface QrCodeCardProps {
  getQrBootstrap: () => Promise<string | null>;
}

export function QrCodeCard({ getQrBootstrap }: QrCodeCardProps) {
  const [dataUrl, setDataUrl] = useState<string | null>(null);
  const [payload, setPayload] = useState<string | null>(null);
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
      const url = await QRCode.toDataURL(json, {
        width: 220,
        margin: 1,
        color: { dark: "#0f172a", light: "#ffffff" },
      });
      setDataUrl(url);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  useEffect(() => {
    void loadQr();
  }, []);

  const handleCopy = async () => {
    if (!payload) return;
    await navigator.clipboard.writeText(payload).catch(() => {});
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1800);
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", alignItems: "center", gap: 14, padding: 8 }}>
      {dataUrl ? (
        <div style={{ background: "#ffffff", padding: 12, borderRadius: 12, boxShadow: "var(--shadow-sm)" }}>
          <img src={dataUrl} alt="Unify pairing QR code" width={200} height={200} style={{ display: "block" }} />
        </div>
      ) : (
        <div
          style={{
            width: 200,
            height: 200,
            borderRadius: 12,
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
      {error && <div className="alert warn" style={{ width: "100%" }}>{error}</div>}
      <div style={{ display: "flex", gap: 8 }}>
        <button type="button" className="btn btn-sm" onClick={() => void loadQr()}>
          <RefreshCw size={13} /> Refresh code
        </button>
        {payload && (
          <button type="button" className="btn btn-sm btn-ghost" onClick={() => void handleCopy()}>
            {copied ? <Check size={13} /> : <Copy size={13} />}
            {copied ? "Copied" : "Copy payload"}
          </button>
        )}
      </div>
    </div>
  );
}
