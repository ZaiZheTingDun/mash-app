import type { Server } from "./server";

export interface Profile {
  id: string;
  name: string;
  server: Server;
}
