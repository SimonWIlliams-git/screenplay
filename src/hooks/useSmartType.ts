import { useEffect, useMemo, useState } from "react";
import { Paragraph, SmartTypeLists } from "../types";

export function useSmartType(
  activeParagraph: Paragraph | null,
  activeText: string,
  selectedBlockIndex: number,
  smartType: SmartTypeLists
) {
  const [smartIndex, setSmartIndex] = useState(0);
  const [smartDismissed, setSmartDismissed] = useState(false);

  useEffect(() => {
    setSmartIndex(0);
    setSmartDismissed(false);
  }, [selectedBlockIndex, activeText]);

  const smartSuggestions = useMemo(() => {
    if (!activeParagraph || smartDismissed) return [];
    const upper = activeText.toUpperCase();
    const trimmed = upper.trim();

    if (activeParagraph.element_type === "Character") {
      if (upper.includes("(")) {
        const prefix = upper.slice(upper.lastIndexOf("("));
        return smartType.extensions
          .filter((ext) => ext.toUpperCase().startsWith(prefix))
          .map((ext) => {
            const base = activeText.slice(0, activeText.lastIndexOf("(")).trimEnd();
            return `${base} ${ext}`;
          })
          .slice(0, 6);
      }
      if (!trimmed) return smartType.characters.slice(0, 6);
      return smartType.characters
        .filter((c) => c.startsWith(trimmed) && c !== trimmed)
        .slice(0, 6);
    }

    if (activeParagraph.element_type === "SceneHeading") {
      if (!trimmed) return smartType.scene_intros.map((i) => `${i} `).slice(0, 5);
      if (!trimmed.includes(".") && trimmed.length <= 8) {
        return smartType.scene_intros
          .filter((i) => i.startsWith(trimmed))
          .map((i) => `${i} `)
          .slice(0, 5);
      }
      if (upper.includes(" - ")) {
        const afterDash = upper.slice(upper.lastIndexOf(" - ") + 3).trim();
        const prefix = activeText.slice(0, activeText.lastIndexOf(" - ") + 3);
        return smartType.times_of_day
          .filter((tod) => tod.startsWith(afterDash) && tod !== afterDash)
          .map((tod) => `${prefix}${tod}`)
          .slice(0, 6);
      }
      const introMatch = smartType.scene_intros.find((intro) =>
        upper.startsWith(`${intro} `)
      );
      if (introMatch) {
        const locPrefix = upper.slice(introMatch.length + 1).trim();
        return smartType.locations
          .filter((l) => l.startsWith(locPrefix) && l !== locPrefix)
          .map((l) => `${introMatch} ${l} - `)
          .slice(0, 6);
      }
    }

    if (activeParagraph.element_type === "Transition") {
      return smartType.transitions
        .filter((tr) => tr.startsWith(trimmed) && tr !== trimmed)
        .slice(0, 6);
    }

    return [];
  }, [activeParagraph, activeText, smartType, smartDismissed]);

  return {
    smartIndex,
    setSmartIndex,
    smartDismissed,
    setSmartDismissed,
    smartSuggestions,
  };
}
