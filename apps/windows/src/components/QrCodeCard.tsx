import { useEffect, useState } from "react";
import QRCode from "qrcode";

interface QrCodeCardProps {
  loadPayload: () => Promise<string | null>;
}

export function QrCodeCard({ loadPayload }: QrCodeCardProps) {
  const [dataUrl, setDataUrl] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [updatedAt, setUpdatedAt] = useState<string | null>(null);

  const refresh = async () => {
    setError(null);
    try {
      const payload = await loadPayload();
      if (!payload) {
        setDataUrl(null);
        setError("Launch inside unify-desktop.exe to generate a live QR code.");
        return;
      }
      const url = await QRCode.toDataURL(payload, {
        width: 220,
        margin: 2,
        color: { dark: "#0f172a", light: "#ffffff" },
      });
      setDataUrl(url);
      setUpdatedAt(new Date().toLocaleTimeString());
    } catch (e) {
      setDataUrl(null);
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  useEffect(() => {
    void refresh();
    const timer = window.setInterval(() => void refresh(), 240_000);
    return () => window.clearInterval(timer);
  }, []);

  return (
    <div
      style={{
        display: "flex",
        gap: 16,
        alignItems: "center",
        padding: 14,
        borderRadius: 10,
        border: "1px solid var(--border)",
        background: "var(--bg)",
        marginBottom: 14,
      }}
    >
      {dataUrl ? (
        <img
          src={dataUrl}
          alt="Unify pairing QR code"
          width={140}
          height={140}
          style={{ borderRadius: 8, background: "#fff", padding: 4 }}
        />
      ) : (
        <div
          style={{
            width: 140,
            height: 140,
            borderRadius: 8,
            border: "1px dashed var(--border)",
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            fontSize: 12,
            color: "var(--text-muted)",
            textAlign: "center",
            padding: 8,
          }}
        >
          {error ?? "Generating QR…"}
        </div>
      )}
      <div style={{ display: "grid", gap: 6 }}>
        <strong style={{ fontSize: 14 }}>Pair with QR Code</strong>
        <p style={{ margin: 0, fontSize: 12, color: "var(--text-muted)", maxWidth: 360 }}>
          Scan from Unify on your Android phone or tablet to start pairing. Codes expire automatically every 5 minutes and contain no private keys — both devices still confirm the 6-digit verification code.
        </p>
        {updatedAt && (
          <span style={{ fontSize: 11, color: "var(--text-muted)" }}>
            Refreshed at {updatedAt}
          </span>
        )}
        <div>
          <button
            type="button"
            onClick={() => void refresh()}
            style={{ padding: "5px 12px", borderRadius: 6, cursor: "pointer", fontSize: 12 }}
          >
            Refresh QR Code
          </button>
        </div>
      </div>
    </div>
  );
}
