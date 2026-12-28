/**
 * Turn an updater failure into something a shopkeeper can act on.
 *
 * The plugin reports in English, and its most common message by far —
 * "Could not fetch a valid release JSON from the remote" — is what a feed
 * returns before the first version has ever been published. Shown raw, inside
 * a Dari interface, it reads as a broken program. It is not: there is simply
 * nothing newer to download, which is the same thing the person is told when
 * they are already up to date.
 *
 * Returns `null` for exactly that case, meaning "no newer version, and nothing
 * went wrong". Anything else returns a sentence to show.
 */
export function updateErrorMessage(e: unknown): string | null {
  const raw = (e as any)?.message ?? String(e ?? "");
  const text = raw.toLowerCase();

  // No feed yet, or a feed that 404s: nothing has been released.
  if (text.includes("release json") || text.includes("404") || text.includes("not found")) {
    return null;
  }
  // No internet at the shop — the ordinary case in a power cut.
  if (
    text.includes("network") ||
    text.includes("dns") ||
    text.includes("timed out") ||
    text.includes("timeout") ||
    text.includes("connect") ||
    text.includes("unreachable")
  ) {
    return "ارتباط با انترنت برقرار نیست. لطفاً بعداً دوباره کوشش کنید.";
  }
  // A real warning: a file was fetched but it is not ours.
  if (text.includes("signature") || text.includes("minisign") || text.includes("pubkey")) {
    return "امضای فایل به‌روزرسانی معتبر نیست. این فایل را نصب نکنید و با مسئول فنی تماس بگیرید.";
  }
  return `بررسی به‌روزرسانی ممکن نشد: ${raw}`;
}
