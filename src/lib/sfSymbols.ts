type SymbolEntry = [name: string, categories: string[], keywords: string];
type SymbolCategory = [id: string, english: string, chinese: string];
export type SfSymbolWeightPaths = [thin: string, bold: string];
type WeightLocation = { block: number; offset: number };

export type SfSymbolSelection = { name: string; outline: string; weights?: WeightLocation };

export type SfSymbolIndex = {
  version: string;
  blockSize: number;
  categories: SymbolCategory[];
  symbols: SymbolEntry[];
  hasWeights?: boolean;
};

const ASSET_ROOT = import.meta.env.BASE_URL + "sf-symbols.local/";
let indexRequest: Promise<SfSymbolIndex> | undefined;
const glyphRequests = new Map<number, Promise<string[]>>();
const weightRequests = new Map<number, Promise<(SfSymbolWeightPaths | null)[]>>();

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

function loadPackBlock<T>(prefix: string, requests: Map<number, Promise<T[]>>, block: number) {
  const existing = requests.get(block);
  if (existing) return existing;
  const request = readPackFile<T[]>(prefix + block + ".json").catch((error) => {
    requests.delete(block);
    throw error;
  });
  requests.set(block, request);
  return request;
}

export function loadSfSymbolBlock(block: number) {
  return loadPackBlock("paths-", glyphRequests, block);
}

export async function loadSfSymbolWeights({ block, offset }: WeightLocation) {
  const paths = (await loadPackBlock("weights-", weightRequests, block))[offset];
  return paths?.[0] && paths[1] ? paths : null;
}
