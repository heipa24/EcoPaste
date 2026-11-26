import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { open } from "@tauri-apps/plugin-dialog";
import { Select, type SelectProps, Space } from "antd";
import type { FC } from "react";
import { useTranslation } from "react-i18next";
import {
  acquireWindowKeepalive,
  importCopySound,
  playCopySound,
  releaseWindowKeepalive,
} from "@/commands";
import Tooltip from "@/components/Tooltip";
import {
  COPY_SOUND_GROUPS,
  type CopySoundId,
  CUSTOM_COPY_SOUND_ID,
  DEFAULT_COPY_SOUND_ID,
  isCopySoundId,
} from "@/constants/copySounds";
import type { Settings } from "@/types/settings";
import { cn } from "@/utils/cn";
import type { PreferenceSetting } from "../../types/preferences";
import ControlFrame from "./ControlFrame";
import type { ControlProps } from "./types";

const AUDIO_EXTENSIONS = [
  "mp3",
  "wav",
  "wave",
  "aac",
  "m4a",
  "flac",
  "ogg",
  "oga",
  "opus",
  "aiff",
  "aif",
  "wma",
];

interface CopySoundControlProps extends ControlProps {
  setting: PreferenceSetting;
  settings: Settings;
  value?: unknown;
}

/**
 * 复制成功提示音选择器：内置音效按 opencode 音效包分组，支持搜索与即时试听；
 * 选择「自定义」时打开文件对话框，由 Rust 校验/转码后写回设置。
 */
const CopySoundControl: FC<CopySoundControlProps> = (props) => {
  const { t } = useTranslation("preferences");
  const { disabled, onChange, setting, settings, value } = props;

  if (setting.control.type !== "copySound") return null;

  const rawValue = typeof value === "string" ? value : DEFAULT_COPY_SOUND_ID;
  const selectedId: CopySoundId =
    rawValue === CUSTOM_COPY_SOUND_ID || isCopySoundId(rawValue)
      ? (rawValue as CopySoundId)
      : DEFAULT_COPY_SOUND_ID;
  const isCustom = selectedId === CUSTOM_COPY_SOUND_ID;
  const customFileName = settings.clipboard.feedback.copySoundFile;
  const customDisplayName =
    settings.clipboard.feedback.copySoundName ?? customFileName;

  const groups = COPY_SOUND_GROUPS.map((group) => {
    const groupLabel = t(`schema.settings.copy.soundStyle.groups.${group.id}`);

    return {
      label: groupLabel,
      options: group.sounds.map((soundId) => {
        return {
          label:
            group.id === "classic"
              ? groupLabel
              : `${groupLabel} ${soundId.slice(soundId.lastIndexOf("-") + 1)}`,
          value: soundId,
        };
      }),
    };
  });

  const customLabel = customDisplayName
    ? t("schema.settings.copy.soundStyle.custom.selected", {
        name: customDisplayName,
      })
    : t("schema.settings.copy.soundStyle.custom.choose");

  const options = [
    ...groups,
    {
      label: t("schema.settings.copy.soundStyle.groups.custom"),
      options: [{ label: customLabel, value: CUSTOM_COPY_SOUND_ID }],
    },
  ] as SelectProps["options"];

  const windowLabel = getCurrentWebviewWindow().label;
  const owner = `preference:${setting.id}`;

  /**
   * 原生文件对话框与导入转码期间保活偏好窗口，避免被 idle destroy。
   */
  const runWithKeepalive = async <T,>(task: () => Promise<T>) => {
    await acquireWindowKeepalive(
      windowLabel,
      owner,
      "import-copy-sound",
      120_000,
    );
    try {
      return await task();
    } finally {
      await releaseWindowKeepalive(windowLabel, owner);
    }
  };

  const pickCustomSound = async () => {
    await runWithKeepalive(async () => {
      const selected = await open({
        directory: false,
        filters: [
          {
            extensions: AUDIO_EXTENSIONS,
            name: t("schema.settings.copy.soundStyle.custom.filterName"),
          },
        ],
        multiple: false,
        title: t("schema.settings.copy.soundStyle.custom.pickTitle"),
      });

      if (typeof selected !== "string") return;

      try {
        await importCopySound(selected);
      } catch {
        // commands 层已统一 toast；导入失败时保持当前音效不变。
        return;
      }

      await playCopySound(CUSTOM_COPY_SOUND_ID);
    });
  };

  const handleChange = async (next: string) => {
    if (next === CUSTOM_COPY_SOUND_ID) {
      await pickCustomSound();
      return;
    }

    if (!isCopySoundId(next)) return;

    await onChange(setting, next);
    await playCopySound(next);
  };

  const handlePreview = async () => {
    await playCopySound(selectedId);
  };

  const iconButtonClass = cn(
    "flex cursor-pointer appearance-none items-center justify-center border-0 bg-transparent p-0 text-ant-tertiary text-xl transition-colors hover:text-ant-primary focus-visible:text-ant-primary motion-reduce:transition-none",
    {
      "cursor-not-allowed text-ant-disabled hover:text-ant-disabled focus-visible:text-ant-disabled":
        disabled,
    },
  );

  return (
    <ControlFrame>
      <Space align="center" size={6}>
        <Select
          className="w-48"
          disabled={disabled}
          onChange={(next) => handleChange(String(next))}
          optionFilterProp="label"
          options={options}
          popupMatchSelectWidth={false}
          showSearch
          value={selectedId}
        />
        {isCustom ? (
          <Tooltip title={t("schema.settings.copy.soundStyle.custom.replace")}>
            <button
              aria-label={t("schema.settings.copy.soundStyle.custom.replace")}
              className={iconButtonClass}
              disabled={disabled}
              onClick={pickCustomSound}
              type="button"
            >
              <i aria-hidden="true" className="i-lucide:folder-open" />
            </button>
          </Tooltip>
        ) : null}
        <Tooltip title={t("schema.settings.copy.sound.preview")}>
          <button
            aria-label={t("schema.settings.copy.sound.preview")}
            className={iconButtonClass}
            disabled={disabled}
            onClick={handlePreview}
            type="button"
          >
            <i aria-hidden="true" className="i-lucide:play" />
          </button>
        </Tooltip>
      </Space>
    </ControlFrame>
  );
};

export default CopySoundControl;
