/**
 * 复制成功提示音的可选音效清单。
 *
 * id 与 `src-tauri/src/clipboard/sound.rs` 的静态表一一对应；opencode 音效
 * 文件名原样作为 id，新增/删除音效时必须两边同时修改。
 */
export const DEFAULT_COPY_SOUND_ID = "classic";

export const CUSTOM_COPY_SOUND_ID = "custom";

export const COPY_SOUND_GROUPS = [
  {
    id: "classic",
    sounds: ["classic"],
  },
  {
    id: "alert",
    sounds: [
      "alert-01",
      "alert-02",
      "alert-03",
      "alert-04",
      "alert-05",
      "alert-06",
      "alert-07",
      "alert-08",
      "alert-09",
      "alert-10",
    ],
  },
  {
    id: "bip-bop",
    sounds: [
      "bip-bop-01",
      "bip-bop-02",
      "bip-bop-03",
      "bip-bop-04",
      "bip-bop-05",
      "bip-bop-06",
      "bip-bop-07",
      "bip-bop-08",
      "bip-bop-09",
      "bip-bop-10",
    ],
  },
  {
    id: "nope",
    sounds: [
      "nope-01",
      "nope-02",
      "nope-03",
      "nope-04",
      "nope-05",
      "nope-06",
      "nope-07",
      "nope-08",
      "nope-09",
      "nope-10",
      "nope-11",
      "nope-12",
    ],
  },
  {
    id: "staplebops",
    sounds: [
      "staplebops-01",
      "staplebops-02",
      "staplebops-03",
      "staplebops-04",
      "staplebops-05",
      "staplebops-06",
      "staplebops-07",
    ],
  },
  {
    id: "yup",
    sounds: ["yup-01", "yup-02", "yup-03", "yup-04", "yup-05", "yup-06"],
  },
] as const;

export type CopySoundId =
  | (typeof COPY_SOUND_GROUPS)[number]["sounds"][number]
  | typeof CUSTOM_COPY_SOUND_ID;

export interface CopySoundGroup {
  id: string;
  sounds: readonly CopySoundId[];
}

export const COPY_SOUND_IDS: readonly CopySoundId[] = COPY_SOUND_GROUPS.flatMap(
  (group) => group.sounds,
);

const COPY_SOUND_ID_SET = new Set<string>(COPY_SOUND_IDS);

/**
 * 判断任意字符串是否为已知内置音效 id；用于吸收旧配置或手改配置里的脏值。
 */
export function isCopySoundId(value: string): value is CopySoundId {
  return COPY_SOUND_ID_SET.has(value);
}
