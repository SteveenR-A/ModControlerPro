import React, { useEffect } from "react";
import { CheckCircle2, AlertCircle, Info, X } from "lucide-react";

export interface ToastMessage {
  id: string;
  type: "success" | "error" | "info";
  text: string;
}

interface ToastProps {
  toasts: ToastMessage[];
  onDismiss: (id: string) => void;
}

export const ToastContainer: React.FC<ToastProps> = ({ toasts, onDismiss }) => {
  return (
    <div className="fixed top-5 right-5 z-50 flex flex-col gap-2.5 max-w-md w-full pointer-events-none">
      {toasts.map((toast) => (
        <ToastItem key={toast.id} toast={toast} onDismiss={onDismiss} />
      ))}
    </div>
  );
};

const ToastItem: React.FC<{ toast: ToastMessage; onDismiss: (id: string) => void }> = ({
  toast,
  onDismiss,
}) => {
  useEffect(() => {
    const timer = setTimeout(() => {
      onDismiss(toast.id);
    }, 4500);
    return () => clearTimeout(timer);
  }, [toast.id, onDismiss]);

  const borderClass =
    toast.type === "success"
      ? "border-emerald-500/60 shadow-[0_0_20px_rgba(46,204,113,0.25)]"
      : toast.type === "error"
      ? "border-red-500/60 shadow-[0_0_20px_rgba(239,68,68,0.25)]"
      : "border-blue-500/60 shadow-[0_0_20px_rgba(59,130,246,0.25)]";

  const icon =
    toast.type === "success" ? (
      <CheckCircle2 className="w-5 h-5 text-emerald-400 shrink-0" />
    ) : toast.type === "error" ? (
      <AlertCircle className="w-5 h-5 text-red-400 shrink-0" />
    ) : (
      <Info className="w-5 h-5 text-blue-400 shrink-0" />
    );

  return (
    <div
      role={toast.type === "error" ? "alert" : "status"}
      className={`pointer-events-auto flex items-start gap-3 p-3.5 rounded-xl bg-[#141720]/95 backdrop-blur-md border text-sm text-gray-200 animate-fade-in ${borderClass}`}
    >
      <div className="mt-0.5">{icon}</div>
      <div className="flex-1 font-medium leading-relaxed">{toast.text}</div>
      <button
        aria-label="Cerrar notificación"
        onClick={() => onDismiss(toast.id)}
        className="text-gray-400 hover:text-gray-200 transition-colors p-1"
      >
        <X className="w-4 h-4" />
      </button>
    </div>
  );
};
