/** Only the newest request for the selected game may update the interface. */
export class GameDataRequests {
  gameId: string | null = null;
  private sequence = 0;

  selectGame(gameId: string | null) {
    if (this.gameId !== gameId) this.sequence++;
    this.gameId = gameId;
  }

  async run<T>(gameId: string, load: () => Promise<T>, apply: (data: T) => void, onError: (error: unknown) => void) {
    if (gameId !== this.gameId) return;
    const sequence = ++this.sequence;
    const current = () => this.gameId === gameId && this.sequence === sequence;
    try {
      const data = await load();
      if (current()) apply(data);
    } catch (error) {
      if (current()) onError(error);
    }
  }
}
