import { openDB, type DBSchema } from "idb";

export interface RecordData {
  uid: string;
  owner: string;
  name: string;
  local: string;
  remote: string;
  upload: boolean;
  total: number;
  resume: boolean;
  external: "file" | "folder" | null;
  phase: "waiting" | "started" | "paused" | "failed";
}
interface Schema extends DBSchema {
  jobs: {
    key: number;
    value: RecordData;
    indexes: { owner: string; uid: string };
  };
}
function openQueue() {
  return openDB<Schema>("termnest-transfers", 1, {
    upgrade(db) {
      const store = db.createObjectStore("jobs", { autoIncrement: true });
      store.createIndex("owner", "owner");
      store.createIndex("uid", "uid", { unique: true });
    },
  });
}
let database: ReturnType<typeof openQueue> | undefined;
const db = () => (database ??= openQueue());
export async function pending(owner: string) {
  return (await db()).getAllFromIndex("jobs", "owner", owner);
}
// IDB transactions serialize changes in submission order. No writes on progress events.
export async function checkpoint(uid: string, data?: RecordData) {
  const tx = (await db()).transaction("jobs", "readwrite");
  const key = await tx.store.index("uid").getKey(uid);
  if (data) await tx.store.put(data, key);
  else if (key !== undefined) await tx.store.delete(key);
  await tx.done;
}
export async function forgetQueue(owner: string) {
  const tx = (await db()).transaction("jobs", "readwrite");
  const keys = await tx.store.index("owner").getAllKeys(owner);
  for (const key of keys) await tx.store.delete(key);
  await tx.done;
}
