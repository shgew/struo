export class StruoError extends Error {
  constructor(message, options) {
    super(message, options);
    this.name = "StruoError";
  }
}
