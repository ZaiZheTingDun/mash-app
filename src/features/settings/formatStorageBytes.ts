const size = new Intl.NumberFormat("zh-CN", { maximumFractionDigits: 1 });

export function formatStorageBytes(bytes: number) {
  if (bytes >= 1024 ** 3) return `${size.format(bytes / 1024 ** 3)} GiB`;
  if (bytes >= 1024 ** 2) return `${size.format(bytes / 1024 ** 2)} MiB`;
  if (bytes >= 1024) return `${size.format(bytes / 1024)} KiB`;
  return `${size.format(bytes)} B`;
}
