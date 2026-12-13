declare module "*?raw" {
  const content: string;
  export default content;
}

interface ImportMeta {
  readonly hot?: {
    dispose(callback: () => void): void;
  };
}
