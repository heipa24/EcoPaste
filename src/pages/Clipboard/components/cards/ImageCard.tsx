import type { CSSProperties, FC } from "react";
import { useTranslation } from "react-i18next";
import { useSnapshot } from "valtio";
import AssetImage from "@/components/AssetImage";
import { settingsState } from "@/stores/settings";
import type { ClipboardItem } from "@/types/clipboard";

/**
 * 图片类卡片：按后端给出的缩略图路径渲染（托管副本 / 外部引用统一由 Rust 解析）。
 * 外部引用的原文件被移动或删除时后端返回空路径，这里降级为缺失占位。
 * 高度按设置限制，宽高来自 DB（width/height），不存在时不展示尺寸文案。
 */
const ImageCard: FC<ClipboardItem> = (props) => {
  const { imageThumbnailPath } = props;
  const { t } = useTranslation("clipboard");
  const { clipboard } = useSnapshot(settingsState);
  const style: CSSProperties = {
    maxHeight: clipboard.display.imageMaxHeight,
  };

  if (!imageThumbnailPath) {
    return (
      <div className="flex items-center gap-1 text-black/40 text-xs dark:text-white/40">
        <div className="i-lucide:image-off size-4 shrink-0" />

        <span>{t("image.missing")}</span>
      </div>
    );
  }

  return (
    <AssetImage className="self-start" src={imageThumbnailPath} style={style} />
  );
};

export default ImageCard;
