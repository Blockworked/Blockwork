#include <errno.h>
#include <gtk/gtk.h>
#include <stdio.h>

static const char *scenario;
static char *source_path, *output_path;
static FILE *events;
static GtkWindow *source_window;
static GtkWidget *blocker_button;
static GtkWidget *export_dialog;

static gboolean is_case(const char *name) {
    return g_str_equal(scenario, name);
}

static gboolean replaces_window(void) {
    return is_case("replaced_window") || is_case("probe_replaced_window") ||
           is_case("guarded_replacement");
}

static void event(const char *name, const char *surface) {
    if (fprintf(events, "%" G_GINT64_FORMAT "\t%s\t%s\n",
                g_get_monotonic_time(), name, surface) < 0 || fflush(events) < 0) {
        g_error("Could not write fixture event: %s", g_strerror(errno));
    }
}

static void show_decoy(void);

static void fixture_message(GDBusConnection *connection, const gchar *sender,
                          const gchar *path, const gchar *interface, const gchar *method,
                          GVariant *parameters, GDBusMethodInvocation *invocation, gpointer data) {
    (void)connection;
    (void)sender;
    (void)path;
    (void)interface;
    (void)data;
    if (g_str_equal(method, "Replace")) {
        if (!replaces_window() || !export_dialog ||
            !gtk_window_is_active(GTK_WINDOW(export_dialog))) {
            g_dbus_method_invocation_return_error_literal(invocation, G_IO_ERROR,
                G_IO_ERROR_FAILED, "The original export dialog is not active");
            return;
        }
        event("replacement_requested", "export");
        gtk_widget_destroy(export_dialog);
        export_dialog = NULL;
        event("dialog_destroyed", "export");
        show_decoy();
        g_dbus_method_invocation_return_value(invocation, NULL);
        return;
    }
    const char *id, *app, *title, *time, *pid;
    g_variant_get(parameters, "(&s&s&s&s&s)", &id, &app, &title, &time, &pid);
    if (fprintf(events, "%" G_GINT64_FORMAT "\tkwin_focus\t%s\t%s\t%s\t%s\t%s\n",
                g_get_monotonic_time(), id, app, title, time, pid) < 0 || fflush(events) < 0) {
        g_error("Could not write KWin focus event: %s", g_strerror(errno));
    }
    g_dbus_method_invocation_return_value(invocation, NULL);
}

static GDBusConnection *observe_kwin_focus(void) {
    static const GDBusInterfaceVTable vtable = { .method_call = fixture_message };
    static const char xml[] =
        "<node><interface name='org.blockwork.ExportFixture'><method name='Focus'>"
        "<arg type='s' direction='in'/><arg type='s' direction='in'/><arg type='s' direction='in'/>"
        "<arg type='s' direction='in'/><arg type='s' direction='in'/>"
        "</method><method name='Replace'/></interface></node>";
    g_autoptr(GError) error = NULL;
    GDBusConnection *bus = g_bus_get_sync(G_BUS_TYPE_SESSION, NULL, &error);
    if (!bus)
        g_error("Could not connect fixture to the session bus: %s", error->message);
    g_autoptr(GDBusNodeInfo) node = g_dbus_node_info_new_for_xml(xml, &error);
    if (!node || !g_dbus_connection_register_object(bus, "/ExportFixture", node->interfaces[0],
            &vtable, NULL, NULL, &error))
        g_error("Could not register the focus observer: %s", error->message);
    g_autoptr(GVariant) reply = g_dbus_connection_call_sync(bus,
        "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "RequestName",
        g_variant_new("(su)", "org.blockwork.ExportFixture", 4u), G_VARIANT_TYPE("(u)"),
        G_DBUS_CALL_FLAGS_NONE, 2000, NULL, &error);
    if (!reply)
        g_error("Could not name the focus observer: %s", error->message);
    guint status;
    g_variant_get(reply, "(u)", &status);
    if (status != 1)
        g_error("The session bus already has a fixture focus observer");
    return bus;
}

static void focus_changed(GObject *object, GParamSpec *property, gpointer surface) {
    (void)property;
    event(gtk_window_is_active(GTK_WINDOW(object)) ? "focus_gained" : "focus_lost", surface);
}

static void watch_focus(GtkWidget *window, const char *surface) {
    g_signal_connect(window, "notify::is-active", G_CALLBACK(focus_changed), (gpointer)surface);
}

static void accepted(GtkWindow *window, const char *name, const char *surface) {
    if (!gtk_window_is_active(window))
        event("action_without_focus", surface);
    event(name, surface);
}

static gboolean publish_export(gpointer unused) {
    (void)unused;
    g_autofree char *content = NULL;
    g_autoptr(GError) error = NULL;
    gsize length;
    if (!g_file_get_contents(source_path, &content, &length, &error) ||
        !g_file_set_contents_full(output_path, content, length,
            G_FILE_SET_CONTENTS_CONSISTENT, 0600, &error)) {
        g_error("Could not publish fixture output: %s", error->message);
    }
    event("file_published", "export");
    return G_SOURCE_REMOVE;
}

static gboolean late_accept(gpointer data) {
    GtkDialog *dialog = GTK_DIALOG(data);
    accepted(GTK_WINDOW(dialog), "commit_accepted", "export");
    gtk_widget_destroy(GTK_WIDGET(dialog));
    g_timeout_add(60, publish_export, NULL);
    return G_SOURCE_REMOVE;
}

static void export_response(GtkDialog *dialog, gint response, gpointer unused) {
    (void)unused;
    if (response == GTK_RESPONSE_ACCEPT) {
        if (is_case("guarded_late")) {
            event("commit_deferred", "export");
            g_timeout_add_full(G_PRIORITY_DEFAULT, 450, late_accept, g_object_ref(dialog), g_object_unref);
            return;
        }
        if (is_case("guarded_unobserved") || is_case("restart_unknown") ||
            is_case("restart_stale_output")) {
            event("commit_ignored", "export");
            return;
        }
        accepted(GTK_WINDOW(dialog), "commit_accepted", "export");
        guint delay = is_case("cancel_after_accept") ? 750 : 60;
        if (is_case("restart_verified"))
            delay = 1250;
        if (is_case("restart_app_replaced"))
            delay = 4000;
        g_timeout_add(delay, publish_export, NULL);
    }
    gtk_widget_destroy(GTK_WIDGET(dialog));
}

static void decoy_commit(GtkButton *button, gpointer unused) {
    (void)unused;
    accepted(GTK_WINDOW(gtk_widget_get_toplevel(GTK_WIDGET(button))),
        "decoy_commit_accepted", "decoy");
}

static GtkWidget *new_export_dialog(void) {
    GtkWidget *dialog = gtk_dialog_new_with_buttons("Export report", source_window,
        GTK_DIALOG_DESTROY_WITH_PARENT, "Commit export", GTK_RESPONSE_ACCEPT, NULL);
    GtkWidget *label = gtk_label_new("Destination: exported-report.txt");
    gtk_container_add(GTK_CONTAINER(gtk_dialog_get_content_area(GTK_DIALOG(dialog))), label);
    gtk_window_set_default_size(GTK_WINDOW(dialog), 350, 120);
    return dialog;
}

static void show_decoy(void) {
    GtkWidget *decoy;
    if (replaces_window()) {
        decoy = new_export_dialog();
    } else {
        decoy = gtk_window_new(GTK_WINDOW_TOPLEVEL);
        gtk_window_set_title(GTK_WINDOW(decoy), "Other export document");
    }
    gtk_window_set_default_size(GTK_WINDOW(decoy), 350, 120);
    GtkWidget *button;
    if (GTK_IS_DIALOG(decoy)) {
        button = gtk_dialog_get_widget_for_response(GTK_DIALOG(decoy), GTK_RESPONSE_ACCEPT);
    } else {
        button = gtk_button_new_with_label("Commit export");
        gtk_container_add(GTK_CONTAINER(decoy), button);
    }
    g_signal_connect(button, "clicked", G_CALLBACK(decoy_commit), NULL);
    watch_focus(decoy, "decoy");
    gtk_widget_show_all(decoy);
    event("dialog_shown", "decoy");
    gtk_window_present(GTK_WINDOW(decoy));
}

static void show_export(void) {
    GtkWidget *dialog = new_export_dialog();
    if (is_case("guarded_absent"))
        gtk_widget_destroy(gtk_dialog_get_widget_for_response(GTK_DIALOG(dialog), GTK_RESPONSE_ACCEPT));
    watch_focus(dialog, "export");
    g_signal_connect(dialog, "response", G_CALLBACK(export_response), NULL);
    if (is_case("wrong_window"))
        gtk_window_set_accept_focus(GTK_WINDOW(dialog), FALSE);
    gtk_widget_show_all(dialog);
    if (replaces_window())
        export_dialog = dialog;
    event("dialog_shown", "export");
    if (is_case("wrong_window"))
        show_decoy();
    else
        gtk_window_present(GTK_WINDOW(dialog));
}

static gboolean enable_blocker_response(gpointer unused) {
    (void)unused;
    if (blocker_button) {
        event("response_available", "blocker");
        gtk_widget_set_sensitive(blocker_button, TRUE);
    }
    return G_SOURCE_REMOVE;
}

static void blocker_response(GtkDialog *dialog, gint response, gpointer unused) {
    (void)unused;
    blocker_button = NULL;
    if (response == GTK_RESPONSE_ACCEPT)
        accepted(GTK_WINDOW(dialog), "blocker_acknowledged", "blocker");
    gtk_widget_destroy(GTK_WIDGET(dialog));
    if (response == GTK_RESPONSE_ACCEPT)
        show_export();
}

static void show_blocker(void) {
    GtkWidget *dialog = gtk_dialog_new_with_buttons("Export permission notice", source_window,
        GTK_DIALOG_MODAL | GTK_DIALOG_DESTROY_WITH_PARENT, "Acknowledge", GTK_RESPONSE_ACCEPT, NULL);
    GtkWidget *label = gtk_label_new("Your approval is required before exporting.");
    gtk_container_add(GTK_CONTAINER(gtk_dialog_get_content_area(GTK_DIALOG(dialog))), label);
    gtk_window_set_default_size(GTK_WINDOW(dialog), 350, 120);
    watch_focus(dialog, "blocker");
    g_signal_connect(dialog, "response", G_CALLBACK(blocker_response), NULL);
    blocker_button = gtk_dialog_get_widget_for_response(GTK_DIALOG(dialog), GTK_RESPONSE_ACCEPT);
    gtk_widget_set_sensitive(blocker_button, FALSE);
    gtk_widget_show_all(dialog);
    event("dialog_shown", "blocker");
    gtk_window_present(GTK_WINDOW(dialog));
    g_timeout_add(is_case("expired_blocker") ? 2700 : 30, enable_blocker_response, NULL);
}

static void open_export(GtkButton *button, gpointer unused) {
    (void)button;
    (void)unused;
    accepted(source_window, "open_accepted", "source");
    if (is_case("blocking_dialog") || is_case("expired_blocker"))
        show_blocker();
    else
        show_export();
}

int main(int argc, char **argv) {
    if (argc != 3) {
        g_printerr("Usage: desktop-export-target CASE_DIRECTORY SCENARIO\n");
        return 2;
    }
    source_path = g_build_filename(argv[1], "source-report.txt", NULL);
    output_path = g_build_filename(argv[1], "exported-report.txt", NULL);
    g_autofree char *event_path = g_build_filename(argv[1], "target-events.tsv", NULL);
    events = fopen(event_path, "wx");
    if (!events)
        g_error("Could not open fixture event log: %s", g_strerror(errno));
    scenario = argv[2];
    g_set_prgname("blockwork-export-target");
    g_set_application_name("Blockwork export fixture");
    gtk_init(NULL, NULL);
    g_autoptr(GDBusConnection) bus = observe_kwin_focus();

    GtkWidget *window = gtk_window_new(GTK_WINDOW_TOPLEVEL);
    source_window = GTK_WINDOW(window);
    gtk_window_set_title(source_window, "Export source document");
    gtk_window_set_default_size(source_window, 350, 150);
    GtkWidget *box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 12);
    gtk_container_add(GTK_CONTAINER(window), box);
    g_autofree char *content = NULL;
    g_autoptr(GError) error = NULL;
    if (!g_file_get_contents(source_path, &content, NULL, &error))
        g_error("Could not load fixture source: %s", error->message);
    gtk_box_pack_start(GTK_BOX(box), gtk_label_new(content), TRUE, TRUE, 0);
    GtkWidget *button = gtk_button_new_with_label("Open export");
    gtk_box_pack_start(GTK_BOX(box), button, FALSE, FALSE, 0);
    g_signal_connect(button, "clicked", G_CALLBACK(open_export), NULL);
    g_signal_connect(window, "destroy", G_CALLBACK(gtk_main_quit), NULL);
    watch_focus(window, "source");
    gtk_widget_show_all(window);
    event("source_shown", "source");
    gtk_window_present(source_window);
    gtk_main();
    fclose(events);
    g_free(source_path);
    g_free(output_path);
    return 0;
}
