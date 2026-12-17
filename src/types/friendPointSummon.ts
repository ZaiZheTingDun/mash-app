export interface FriendPointSummonOptions {
  cleanupOnly: boolean;
  batchLimit: number | null;
  sellServants: boolean;
  emberStars: number[];
  craftMode: "qpEfficient" | "fast" | null;
}
