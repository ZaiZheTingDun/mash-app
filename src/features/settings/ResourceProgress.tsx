import { ClockIcon, DownloadIcon } from "@radix-ui/react-icons";
import type { ResourceDownloadProgress } from "../../types/resourceDownload";
import { formatProgress } from "./resourceDownload";

interface ResourceProgressProps {
  label: string;
  progress: ResourceDownloadProgress | null;
}

export function ResourceProgress({ label, progress }: ResourceProgressProps) {
  const { title, value, amount, speed, eta } = formatProgress(progress);
  return (
    <div className="resource-progress">
      <div className="resource-progress-heading">
        <span role="status">{title}</span>
        {value !== null && <strong>{value}%</strong>}
      </div>
      <div className="resource-progress-track">
        <progress aria-label={`${label}下载进度`} max={100} value={value ?? undefined} />
      </div>
      {amount && (
        <div className="resource-progress-stats">
          <span>{amount}</span>
          {speed && (
            <div className="resource-progress-metrics">
              <span><DownloadIcon aria-hidden="true" />{speed}</span>
              {eta && <span><ClockIcon aria-hidden="true" />{eta}</span>}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
