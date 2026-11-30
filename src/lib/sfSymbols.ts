type SymbolEntry = [name: string, categories: string[], keywords: string];
type SymbolCategory = [id: string, english: string, chinese: string];

export type SfSymbolIndex = {
  version: string;
  blockSize: number;
  categories: SymbolCategory[];
  symbols: SymbolEntry[];
};

const ASSET_ROOT = import.meta.env.BASE_URL + "sf-symbols.local/";
let indexRequest: Promise<SfSymbolIndex> | undefined;
const glyphRequests = new Map<number, Promise<string[]>>();

async function readPackFile<T>(file: string): Promise<T> {
  const response = await fetch(ASSET_ROOT + file);
  if (!response.ok) throw new Error("Could not load " + file);
  return response.json() as Promise<T>;
}

export function loadSfSymbolIndex() {
  indexRequest ??= readPackFile<SfSymbolIndex>("index.json").then((index) => {
    if (!Number.isInteger(index.blockSize) || index.blockSize <= 0 || !index.symbols?.length || !index.categories?.length) {
      throw new Error("Invalid SF Symbols index");
    }
    return index;
  }).catch((error) => {
    indexRequest = undefined;
    throw error;
  });
  return indexRequest;
}

export function loadSfSymbolBlock(block: number) {
  const existing = glyphRequests.get(block);
  if (existing) return existing;
  const request = readPackFile<string[]>("paths-" + block + ".json").catch((error) => {
    glyphRequests.delete(block);
    throw error;
  });
  glyphRequests.set(block, request);
  return request;
}
