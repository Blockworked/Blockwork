import QtQuick
import QtTest
import com.blockworked.Blockwork 1.0

Item {
    id: scene
    width: 600
    height: 120

    Component {
        id: component
        PageHeader {
            width: scene.width
            Text { text: "Title" }
        }
    }

    TestCase {
        name: "PageHeader"
        when: windowShown

        function test_logo_is_part_of_the_header() {
            const header = createTemporaryObject(component, scene);
            verify(header);
            const logo = findChild(header, "pageHeaderLogo");
            verify(logo);
            compare(logo.visible, Qt.platform.os !== "osx");
            verify(logo.source.toString().endsWith("/icons/blockwork.png"));
        }

        function test_logo_can_be_hidden() {
            const header = createTemporaryObject(component, scene, { logoVisible: false });
            verify(header);
            verify(!findChild(header, "pageHeaderLogo").visible);
        }
    }
}
