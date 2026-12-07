// The AI model behind "Find similar" (downloaded only when asked for), and preparing images to be
// compared. Shared by the page and the Settings dialog.

import {
  aiModelStatus,
  downloadAiModel,
  onModelProgress,
  onSimilarProgress,
  prepareSimilar,
  removeAiModel,
  type ImageEntry,
  type Progress,
} from "./api";

class Similar {
  /** Whether the AI model is downloaded; null until known. */
  installed = $state<boolean | null>(null);
  /** How big the model's download is, in bytes. */
  downloadBytes = $state(0);
  /** While the model is downloading: how far it has got, in bytes. */
  download = $state<Progress | null>(null);
  /** While images are being prepared (and it isn't finished): how far it has got. */
  preparing = $state<Progress | null>(null);
  /** True while a search someone asked for waits for preparing, so its progress is shown clearly. */
  waiting = $state(false);

  /** Counts preparing runs, so an older run finishing doesn't clear a newer one's progress. */
  private run = 0;

  constructor() {
    onSimilarProgress((p) => (this.preparing = p.done < p.total ? p : null));
    onModelProgress((p) => {
      if (this.download) this.download = p;
    });
  }

  async check() {
    const status = await aiModelStatus();
    this.installed = status.installed;
    this.downloadBytes = status.downloadBytes;
    // Settings may have been closed and opened again while downloading.
    if (status.downloading && !this.download) this.download = { done: 0, total: status.downloadBytes };
  }

  async downloadModel() {
    this.download = { done: 0, total: this.downloadBytes };
    try {
      await downloadAiModel();
      this.installed = true;
    } finally {
      this.download = null;
    }
  }

  async removeModel() {
    await removeAiModel();
    this.installed = false;
  }

  /**
   * Prepares images for comparing (with `ai`, for "Find similar" too). Resolves to true when
   * they're ready, false if another run took over. A `background` run never takes over from a
   * search that's waiting.
   */
  async prepare(images: ImageEntry[], ai: boolean, background = false): Promise<boolean> {
    if (background && this.waiting) return false;
    const run = ++this.run;
    try {
      return await prepareSimilar(images, ai);
    } finally {
      if (run === this.run) this.preparing = null;
    }
  }
}

export const similar = new Similar();
