import { availableParallelism } from "node:os";

export const WORKER_MEMORY_BYTES: number = 768 * 1024 * 1024;
export const CPU_SHARE: number = 0.75;

export interface WorkerBudget {
  cores: number;
  availableMemoryBytes: number;
  workerMemoryBytes: number;
}

export function resolveMaxWorkers({
  cores,
  availableMemoryBytes,
  workerMemoryBytes,
}: WorkerBudget): number {
  const byCores = Math.round(cores * CPU_SHARE);
  const byMemory = Math.floor(availableMemoryBytes / workerMemoryBytes);

  return Math.max(1, Math.min(byCores, byMemory));
}

export function defaultMaxWorkers(): number {
  return resolveMaxWorkers({
    cores: availableParallelism(),
    availableMemoryBytes: process.availableMemory(),
    workerMemoryBytes: WORKER_MEMORY_BYTES,
  });
}
