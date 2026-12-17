#include <wx/wxprec.h>
#include <wx/wx.h>
#include "wxdragon.h"
#include "wx/dialog.h"
#include <algorithm>
#include <cmath>

extern "C" {

wxd_Dialog_t*
wxd_Dialog_Create(wxd_Window_t* parent, const char* title, wxd_Style_t style, int x, int y,
                  int width, int height)
{
    wxWindow* wx_parent = (wxWindow*)parent;
    wxString wx_title = wxString::FromUTF8(title ? title : "");

    wxPoint pos = wxd_cpp_utils::to_wx(wxd_Point{x, y});
    wxSize size = wxd_cpp_utils::to_wx(wxd_Size{width, height});

    // Create the dialog with the provided parameters
    wxDialog* dialog = new wxDialog();
    if (!dialog->Create(wx_parent, wxID_ANY, wx_title, pos, size, style)) {
        delete dialog;
        return nullptr;
    }

    return (wxd_Dialog_t*)dialog;
}

// Opt in only for windows that supply their own title bar and border.
WXD_EXPORTED int wxd_Dialog_ShapedStyle()
{
    return wxBORDER_NONE | wxFRAME_SHAPED;
}

WXD_EXPORTED void wxd_Dialog_RoundCorners(wxd_Dialog_t* dlg, int radiusDip)
{
    auto* dialog = reinterpret_cast<wxDialog*>(dlg);
    if (!dialog || !dialog->HasFlag(wxFRAME_SHAPED) || radiusDip <= 0)
        return;

    // Use a window region so child widgets and the input area follow the
    // outline too. Only the two corner strips need individual scanlines.
    auto shape = [dialog, radiusDip, previous = wxSize(), oldRadius = 0]() mutable {
        const wxSize size = dialog->GetSize();
        const int r = std::min({dialog->FromDIP(radiusDip), size.x / 2, size.y / 2});
        if (r <= 0 || (size == previous && r == oldRadius))
            return;
        previous = size;
        oldRadius = r;
        wxRegion region(0, r, size.x, size.y - 2 * r);
        for (int y = 0; y < r; ++y) {
            const double dy = r - y - 0.5;
            const int x = wxRound(r - std::sqrt(double(r) * r - dy * dy));
            region.Union(x, y, size.x - 2 * x, 1);
            region.Union(x, size.y - y - 1, size.x - 2 * x, 1);
        }
        dialog->SetShape(region);
    };
    shape();
    dialog->Bind(wxEVT_SIZE, [shape](wxSizeEvent& event) mutable {
        shape();
        event.Skip();
    });
}

void
wxd_Dialog_SetIcon(wxd_Dialog* dlg, const wxd_Bitmap_t* bitmap)
{
    if (!dlg || !bitmap)
        return;

    wxDialog* dialog = reinterpret_cast<wxDialog*>(dlg);
    const wxBitmap* bmp = reinterpret_cast<const wxBitmap*>(bitmap);

    if (!bmp->IsOk())
        return;

    wxIcon icon;
    icon.CopyFromBitmap(*bmp);
    if (icon.IsOk()) {
        dialog->SetIcon(icon);
    }
}

void
wxd_Dialog_ShowWithoutActivating(wxd_Dialog* self)
{
    if (self)
        reinterpret_cast<wxDialog*>(self)->ShowWithoutActivating();
}

int
wxd_Dialog_ShowModal(wxd_Dialog* self)
{
    if (!self)
        return wxID_NONE; // Or some other error indicator, wxDialog::ShowModal returns int
    return ((wxDialog*)self)->ShowModal();
}

void
wxd_Dialog_EndModal(wxd_Dialog* self, int retCode)
{
    if (!self)
        return;
    ((wxDialog*)self)->EndModal(retCode);
}

void
wxd_Dialog_SetEscapeId(wxd_Dialog* self, int id)
{
    if (!self)
        return;
    ((wxDialog*)self)->SetEscapeId(id);
}

int
wxd_Dialog_GetEscapeId(wxd_Dialog* self)
{
    if (!self)
        return wxID_NONE;
    return ((wxDialog*)self)->GetEscapeId();
}

void
wxd_Dialog_SetAffirmativeId(wxd_Dialog* self, int id)
{
    if (!self)
        return;
    ((wxDialog*)self)->SetAffirmativeId(id);
}

int
wxd_Dialog_GetAffirmativeId(wxd_Dialog* self)
{
    if (!self)
        return wxID_OK; // Default is wxID_OK
    return ((wxDialog*)self)->GetAffirmativeId();
}

void
wxd_Dialog_SetReturnCode(wxd_Dialog* self, int retCode)
{
    if (!self)
        return;
    ((wxDialog*)self)->SetReturnCode(retCode);
}

int
wxd_Dialog_GetReturnCode(wxd_Dialog* self)
{
    if (!self)
        return 0;
    return ((wxDialog*)self)->GetReturnCode();
}

// Note: wxDialog itself is usually not created directly with a simple 'Create' function in this C API.
// Derived dialogs (like wxMessageDialog) will have their own creation functions that return a wxd_Dialog* or wxd_SpecificDialog* castable to wxd_Dialog*.
// Destruction is handled by wxd_Window_Destroy, as wxDialog inherits from wxWindow.

} // extern "C"