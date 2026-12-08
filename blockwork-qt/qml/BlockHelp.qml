import QtQuick
import "BlockCatalogData.js" as Vocabulary

QtObject {
    function explainer(type) {
        const entry = Vocabulary.data.help[type];
        return entry ? qsTranslate("BlockHelp", entry.$tr) : "";
    }

    function title(type) {
        const entry = Vocabulary.data.titles[type];
        if (entry) return qsTranslate("BlockHelp", entry.$tr);
        const words = String(type).replace(/([a-z0-9])([A-Z])/g, "$1 $2").toLowerCase();
        return words.charAt(0).toUpperCase() + words.slice(1);
    }
}
