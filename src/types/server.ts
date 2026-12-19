export const SERVERS = ["CN", "JP", "TW"] as const;
export type Server = (typeof SERVERS)[number];

export const SERVER_LABELS: Record<Server, string> = {
  JP: "日服",
  CN: "国服",
  TW: "繁体字服",
};

export function isServer(value: unknown): value is Server {
  return SERVERS.some((server) => server === value);
}
