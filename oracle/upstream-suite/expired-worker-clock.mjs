// SPDX-License-Identifier: GPL-3.0-only
// Run the unmodified upstream search worker on its expired-deadline branch.
import { isMainThread } from "node:worker_threads";
if (!isMainThread) {
  let time = 0;
  Date.now = () => (time += 60_000);
}
