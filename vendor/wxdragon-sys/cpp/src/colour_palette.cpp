// Impress shared nonmodal swatches. Callbacks and windows stay on the UI thread.
#include <wx/wx.h>
#include <wx/popupwin.h>
#include <wx/display.h>
#include <wx/dcbuffer.h>
#include <wx/dcgraph.h>
#include <wx/colordlg.h>
#include <wx/bmpcbox.h>
#include <wx/weakref.h>
#include <wx/eventfilter.h>
#include <wx/artprov.h>
#include <wx/statline.h>
#include <wx/dcmemory.h>
#include <wx/tooltip.h>
#include <algorithm>
#include <array>
#include <vector>
#include <unordered_map>
#include "../include/wxdragon.h"
#ifdef __WXGTK3__
#include <gtk/gtk.h>
#endif
namespace {
using Callback = int (*)(void*, int, const char*);
constexpr int Apply=0, Add=1, Remove=2, Closed=3, Open=4;
const char* standard[] = {
 "#000000","#404040","#808080","#C0C0C0","#FFFFFF","#203864","#2F5597","#4472C4",
 "#008C88","#548235","#A9D18E","#FFFF00","#BF9000","#ED7D31","#FF0000","#C00000",
 "#7030A0","#FFC0DD","#9EE6F5","#BDD7EE","#B6DFD7","#D5E8C1","#F8CBAD","#D8C5E7"
};
const char* chartColors[] = {
 "#ED4345","#0AAC9C","#8854DA","#FFB02E","#3891DF","#ED5C9E",
 "#172541","#6C7C8D","#D8DFE7","#FFFFFF","#BA1545","#E94A29",
 "#FF941F","#FFDC3B","#91BB2A","#10986A","#00A5BE","#3176D8",
 "#4334B8","#8B36C6","#D72F82","#813E2F","#615341","#243C3B"
};
std::vector<wxString> lines(const char* input) {
 std::vector<wxString> out;
 for(const auto& line:wxSplit(wxString::FromUTF8(input?input:""),'\n')) if(!line.empty())out.push_back(line);
 return out;
}
void noMouseFocus(wxWindow* window) {
#ifdef __WXGTK3__
 gtk_widget_set_can_focus(window->GetHandle(),false);
#endif
}
wxColour edge(){return wxSystemSettings::GetColour(wxSYS_COLOUR_BTNSHADOW);}
wxColour accent(){return wxSystemSettings::GetColour(wxSYS_COLOUR_HIGHLIGHT);}
wxColour muted(){auto f=wxSystemSettings::GetColour(wxSYS_COLOUR_WINDOWTEXT),b=wxSystemSettings::GetColour(wxSYS_COLOUR_WINDOW);return wxColour((f.Red()*3+b.Red()*2)/5,(f.Green()*3+b.Green()*2)/5,(f.Blue()*3+b.Blue()*2)/5);}
wxBitmap automaticChip(wxWindow* window,const wxString& color){
 const int side=window->FromDIP(18);
 wxBitmap bitmap(side,side);
 wxMemoryDC dc(bitmap);
 dc.SetBackground(wxBrush(window->GetBackgroundColour()));
 dc.Clear();
 dc.SetBrush(wxBrush(color.empty()?*wxWHITE:wxColour(color)));
 dc.SetPen(wxPen(edge()));
 dc.DrawCircle(side/2,side/2,side/2-1);
 if(color.empty()){
  dc.SetPen(wxPen(wxColour(195,45,35),window->FromDIP(2)));
  dc.DrawLine(side/6,side*5/6,side*5/6,side/6);
 }
 dc.SelectObject(wxNullBitmap);
 return bitmap;
}
class Chip:public wxControl {
public:
 wxString color;bool selected=false,keyboard=false,hovered=false,empty=false;
 std::function<void()> activate;
 Chip(wxWindow* parent,const wxString& name,int side):wxControl(parent,wxID_ANY,wxDefaultPosition,parent->FromDIP(wxSize(side,side)),wxBORDER_NONE){
  SetMinSize(GetSize());SetName(name);SetToolTip(name);SetBackgroundStyle(wxBG_STYLE_PAINT);noMouseFocus(this);
  Bind(wxEVT_PAINT,[this](wxPaintEvent&){Paint();});
  Bind(wxEVT_LEFT_UP,[this](wxMouseEvent&){if(!empty&&activate)activate();});
  Bind(wxEVT_ENTER_WINDOW,[this](wxMouseEvent&){hovered=true;Refresh();});
  Bind(wxEVT_LEAVE_WINDOW,[this](wxMouseEvent&){hovered=false;Refresh();});
 }
 bool chart=false;
 bool AcceptsFocus()const override{return false;}
private:
 void Paint(){
  wxAutoBufferedPaintDC buffer(this);
  buffer.SetBackground(wxBrush(GetParent()->GetBackgroundColour()));
  buffer.Clear();
#if wxUSE_GRAPHICS_CONTEXT
  wxGCDC dc(buffer);
#else
  wxDC& dc=buffer;
#endif
  const wxSize size=GetClientSize();
  const wxPoint center(size.x/2,size.y/2);
  const int radius=std::min(size.x,size.y)/2-FromDIP(3);
  if(radius<=0)return;
  if(empty){
   dc.SetPen(wxPen(edge(),FromDIP(1),wxPENSTYLE_SHORT_DASH));
   dc.SetBrush(*wxTRANSPARENT_BRUSH);
   dc.DrawCircle(center,radius);
   return;
  }
  const wxColour fill(color.empty() ? "#000000" : color);
  dc.SetPen(wxPen(chart ? (color=="#FFFFFF" ? wxColour("#CED7E6") : fill) : edge(),FromDIP(1)));
  dc.SetBrush(wxBrush(fill));
  dc.DrawCircle(center,radius);
  if(selected||hovered||keyboard){
   dc.SetPen(wxPen(chart ? wxColour("#345ED6") : (selected||keyboard?accent():edge()),FromDIP(2)));
   dc.SetBrush(*wxTRANSPARENT_BRUSH);
   dc.DrawCircle(center,radius+FromDIP(2));
  }
  if(selected && !chart){
   const int brightness=fill.Red()*299+fill.Green()*587+fill.Blue()*114;
   dc.SetPen(wxPen(brightness>128000?wxColour(34,34,34):*wxWHITE,FromDIP(2)));
   dc.DrawLine(center.x-FromDIP(5),center.y,center.x-FromDIP(1),center.y+FromDIP(4));
   dc.DrawLine(center.x-FromDIP(1),center.y+FromDIP(4),center.x+FromDIP(6),center.y-FromDIP(4));
  }
 }
};
constexpr int RecentStart = sizeof(standard) / sizeof(standard[0]);
constexpr int RecentCount = 5;
// Keep the same column when navigating vertically past the shorter history row.
constexpr int CustomStart = RecentStart + 8;
constexpr int AddButton = CustomStart + 16;
constexpr int DeleteButton = AddButton + 1;
class Palette;
Palette* activePalette=nullptr;
class Palette final:public wxPopupTransientWindow,public wxEventFilter {
 wxWeakRef<wxWindow> owner,previousFocus;Callback callback;void* context;
 std::vector<wxString> labels,custom,recent,names;std::array<Chip*,AddButton> chips{};
 wxButton *automatic,*add,*remove;wxStaticText *count;
 bool chart=false;
 wxString selected;int customIndex=-1,keyboardIndex=-1;bool choosing=false,closing=false;
public:
 Palette(wxWindow* parent,const wxPoint& point,const char* initial,int automaticRgb,const char* chartField,const char* customs,const char* history,const char* strings,const char* standardNames,const wxBitmapBundle& addIcon,const wxBitmapBundle& addDisabled,const wxBitmapBundle& deleteIcon,const wxBitmapBundle& deleteDisabled,Callback fn,void* data)
 :wxPopupTransientWindow(parent,wxBORDER_NONE|wxPU_CONTAINS_CONTROLS|wxFRAME_SHAPED),owner(parent),previousFocus(wxWindow::FindFocus()),callback(fn),context(data),labels(lines(strings)),custom(lines(customs)),recent(lines(history)),names(lines(standardNames)),selected(wxString::FromUTF8(initial?initial:"")){
  wxString automaticColor;
  if(automaticRgb>=0){
   const wxColour rgb((automaticRgb>>16)&255,(automaticRgb>>8)&255,automaticRgb&255);
   automaticColor=rgb.GetAsString(wxC2S_HTML_SYNTAX);
  }
  recent.resize(std::min(recent.size(),size_t(RecentCount)));
  custom.resize(std::min(custom.size(),size_t(16)));SetName(Label(5));SetBackgroundStyle(wxBG_STYLE_PAINT);SetBackgroundColour(wxSystemSettings::GetColour(wxSYS_COLOUR_WINDOW));
  auto* panel=new wxPanel(this);panel->SetBackgroundColour(GetBackgroundColour());auto* root=new wxBoxSizer(wxVERTICAL);
  chart = chartField != nullptr;
  if (chart) {
   panel->SetBackgroundColour(parent->GetBackgroundColour());
   panel->SetForegroundColour(parent->GetForegroundColour());
   SetBackgroundColour(panel->GetBackgroundColour());
   auto* title=Heading(panel, wxString::FromUTF8(chartField).Left(48));
   title->SetForegroundColour(panel->GetForegroundColour());
   title->SetWindowStyleFlag(wxST_ELLIPSIZE_END);
   title->SetMinSize(FromDIP(wxSize(224,22)));
   title->SetMaxSize(FromDIP(wxSize(224,22)));
   root->Add(title,0,wxLEFT|wxTOP,FromDIP(14));
   auto* grid=new wxGridSizer(4,6,FromDIP(4),FromDIP(6));
   for(int i=0;i<RecentStart;i++) {
    auto* chip=new Chip(panel,chartColors[i],34);
    chip->chart=true;
    chip->color=chartColors[i];
    chip->activate=[this,i]{Select(chartColors[i],-1);};
    chips[i]=chip;
    grid->Add(chip,0,wxEXPAND);
   }
   root->Add(grid,0,wxALL,FromDIP(11));
   root->Add(new wxStaticLine(panel),0,wxEXPAND|wxLEFT|wxRIGHT,FromDIP(12));
   add=new wxButton(panel,wxID_ANY,Label(7),wxDefaultPosition,wxDefaultSize,wxBU_LEFT|wxBORDER_NONE);
   add->SetBackgroundColour(panel->GetBackgroundColour());
   add->SetForegroundColour(panel->GetForegroundColour());
   noMouseFocus(add);
   add->SetBitmap(automaticChip(panel,selected));
   add->SetBitmapMargins(FromDIP(7),0);
   add->SetMinSize(FromDIP(wxSize(-1,38)));
   add->Bind(wxEVT_BUTTON,[this](wxCommandEvent&){Choose();});
   root->Add(add,0,wxEXPAND|wxALL,FromDIP(5));
  } else {
  automatic=new wxButton(panel,wxID_ANY,Label(0),wxDefaultPosition,wxDefaultSize,wxBU_LEFT|wxBORDER_NONE);noMouseFocus(automatic);automatic->SetMinSize(FromDIP(wxSize(-1,43)));automatic->SetBitmap(automaticChip(this,automaticColor));
  automatic->Bind(wxEVT_BUTTON,[this](wxCommandEvent&){keyboardIndex=-1;Select("",-1);});root->Add(automatic,0,wxEXPAND|wxLEFT|wxRIGHT,FromDIP(10));root->Add(new wxStaticLine(panel),0,wxEXPAND);
  auto* body=new wxBoxSizer(wxVERTICAL);body->Add(Heading(panel,Label(1)),0,wxBOTTOM,FromDIP(6));auto* grid=new wxGridSizer(3,8,FromDIP(2),FromDIP(2));
  for(int i=0;i<24;i++){auto* chip=new Chip(panel,i<int(names.size())?names[i]:wxString(standard[i]),36);chip->color=standard[i];chip->activate=[this,i]{keyboardIndex=i;Select(standard[i],-1);};chips[i]=chip;grid->Add(chip,0,wxEXPAND);}body->Add(grid,0,wxEXPAND);
  // A null history omits the row. An empty string keeps all five slots.
  if (history) {
   body->Add(Heading(panel,Label(6)),0,wxTOP|wxBOTTOM,FromDIP(8));
   auto* recentGrid = new wxGridSizer(0, 8, FromDIP(2), FromDIP(2));
   for (int i = 0; i < RecentCount; ++i) {
    auto* chip = new Chip(panel, "", 36);
    chip->activate = [this, i] {
     keyboardIndex = RecentStart + i;
     Select(recent[i], -1);
    };
    chips[RecentStart + i] = chip;
    recentGrid->Add(chip, 0, wxEXPAND);
   }
   body->Add(recentGrid, 0, wxEXPAND);
  }
  auto* header=new wxBoxSizer(wxHORIZONTAL);header->Add(Heading(panel,Label(2)),1,wxALIGN_CENTER_VERTICAL);count=new wxStaticText(panel,wxID_ANY,"");count->SetForegroundColour(muted());header->Add(count,0,wxALIGN_CENTER_VERTICAL);body->Add(header,0,wxEXPAND|wxTOP|wxBOTTOM,FromDIP(12));
  auto* customsGrid=new wxGridSizer(2,8,FromDIP(2),FromDIP(2));for(int i=0;i<16;i++){auto* chip=new Chip(panel,"",37);chip->activate=[this,i]{if(i<int(custom.size())){keyboardIndex=CustomStart+i;Select(custom[i],i);}};chips[CustomStart+i]=chip;customsGrid->Add(chip,0,wxEXPAND);}body->Add(customsGrid,0,wxEXPAND);
  auto* actions=new wxBoxSizer(wxHORIZONTAL);add=new wxButton(panel,wxID_ANY,Label(3));remove=new wxButton(panel,wxID_ANY,Label(4));for(auto* b:{add,remove}){noMouseFocus(b);b->SetMinSize(FromDIP(wxSize(92,34)));}
  add->SetBitmap(addIcon);add->SetBitmapDisabled(addDisabled);
  remove->SetBitmap(deleteIcon);remove->SetBitmapDisabled(deleteDisabled);
  for(auto* b:{add,remove}){
   b->SetBitmapMargins(FromDIP(6),0);
   b->SetMinSize(wxSize(std::max(FromDIP(92),b->GetBestSize().x+FromDIP(12)),FromDIP(34)));
  }
  add->Bind(wxEVT_BUTTON,[this](wxCommandEvent&){Choose();});remove->Bind(wxEVT_BUTTON,[this](wxCommandEvent&){Delete();});actions->Add(add,0,wxRIGHT,FromDIP(9));actions->Add(remove);body->Add(actions,0,wxTOP,FromDIP(12));root->Add(body,0,wxALL,FromDIP(16));
  }
  panel->SetSizerAndFit(root);auto* outer=new wxBoxSizer(wxVERTICAL);outer->Add(panel,1,wxEXPAND|wxALL,FromDIP(1));SetSizerAndFit(outer);
  Bind(wxEVT_PAINT,[this](wxPaintEvent&){wxPaintDC dc(this);dc.SetBrush(wxBrush(GetBackgroundColour()));dc.SetPen(wxPen(edge()));auto r=GetClientRect();r.Deflate(0,0);dc.DrawRoundedRectangle(r,FromDIP(8));});
  wxBitmap mask(GetSize().x,GetSize().y,1);wxMemoryDC shape(mask);shape.SetBackground(*wxBLACK_BRUSH);shape.Clear();shape.SetPen(*wxWHITE_PEN);shape.SetBrush(*wxWHITE_BRUSH);shape.DrawRoundedRectangle(0,0,GetSize().x,GetSize().y,FromDIP(8));shape.SelectObject(wxNullBitmap);SetShape(wxRegion(mask,*wxBLACK));
  wxToolTip::Enable(false);wxToolTip::Enable(true);
  if (!chart) for(int i=0;i<int(custom.size());i++)if(custom[i].CmpNoCase(selected)==0){customIndex=i;break;}
  if (chart) keyboardIndex=AddButton;
  Update();
  for (int i = 0; i < AddButton; ++i) {
   if (chips[i] && chips[i]->selected) {
    keyboardIndex = i;
    break;
   }
  }
  Update();
  wxPoint origin=point;
  if (chart) {
   const wxRect area=wxDisplay(parent).GetClientArea();
   int above=point.y-GetSize().y-FromDIP(5);
   origin.y=above>=area.y ? above : point.y+FromDIP(40);
  }
  Position(origin,wxSize(0,0));wxEvtHandler::AddFilter(this);activePalette=this;Popup(previousFocus);
 }
 ~Palette()override{if(activePalette==this)activePalette=nullptr;wxEvtHandler::RemoveFilter(this);if(callback)callback(context,Closed,"");}
 int FilterEvent(wxEvent& event)override{
  if(choosing||closing||!IsShown())return Event_Skip;
  if(event.GetEventType()==wxEVT_CHAR)return Event_Processed;
  if(event.GetEventType()!=wxEVT_KEY_DOWN)return Event_Skip;
  auto& key=static_cast<wxKeyEvent&>(event);return HandleKey(key.GetKeyCode(),key.ShiftDown());
 }
 bool NativeKey(void* raw){
#ifdef __WXGTK3__
  if(choosing||closing||!IsShown())return false;
  auto* event=static_cast<GdkEvent*>(raw);if(event->type!=GDK_KEY_PRESS&&event->type!=GDK_KEY_RELEASE)return false;
  if(event->type==GDK_KEY_RELEASE)return true;
  auto& key=event->key;int code=0;
  switch(key.keyval){
   case GDK_KEY_Escape:code=WXK_ESCAPE;break;case GDK_KEY_Return:case GDK_KEY_KP_Enter:code=WXK_RETURN;break;
   case GDK_KEY_space:code=WXK_SPACE;break;case GDK_KEY_Delete:code=WXK_DELETE;break;
   case GDK_KEY_Left:code=WXK_LEFT;break;case GDK_KEY_Right:code=WXK_RIGHT;break;
   case GDK_KEY_Up:code=WXK_UP;break;case GDK_KEY_Down:code=WXK_DOWN;break;
   case GDK_KEY_Tab:case GDK_KEY_ISO_Left_Tab:code=WXK_TAB;break;case GDK_KEY_Home:code=WXK_HOME;break;case GDK_KEY_End:code=WXK_END;break;
  }
  // Application shortcuts dismiss the picker and continue normally.
  if((key.state&(GDK_CONTROL_MASK|GDK_MOD1_MASK))&&key.keyval!=GDK_KEY_Control_L&&key.keyval!=GDK_KEY_Control_R&&key.keyval!=GDK_KEY_Alt_L&&key.keyval!=GDK_KEY_Alt_R){ClosePalette();return false;}
  HandleKey(code,(key.state&GDK_SHIFT_MASK)!=0);return true;
#else
  return false;
#endif
 }
 int HandleKey(int code,bool shift){
  if(code==WXK_ESCAPE){ClosePalette();return Event_Processed;}if(code==WXK_RETURN||code==WXK_NUMPAD_ENTER||code==WXK_SPACE){Activate();return Event_Processed;}if(code==WXK_DELETE){Delete();return Event_Processed;}
  if(chart){
   // The 4 by 6 grid and More colors form a single keyboard loop.
   int i=keyboardIndex==AddButton ? RecentStart : keyboardIndex;
   if(code==WXK_HOME)i=0;
   else if(code==WXK_END)i=RecentStart;
   else if(code==WXK_UP)i=i==RecentStart ? RecentStart-1 : i-6;
   else if(code==WXK_DOWN)i=i==RecentStart ? 0 : i+6;
   else if(code==WXK_LEFT || (code==WXK_TAB && shift))--i;
   else if(code==WXK_RIGHT || code==WXK_TAB)++i;
   else return Event_Processed;
   keyboardIndex=i<0 ? AddButton : i==RecentStart+1 && code!=WXK_DOWN ? 0 : i>=RecentStart ? AddButton : i;
   Update();
   return Event_Processed;
  }
  int step=0;if(code==WXK_LEFT)step=-1;else if(code==WXK_RIGHT)step=1;else if(code==WXK_UP)step=-8;else if(code==WXK_DOWN)step=8;else if(code==WXK_TAB)step=shift?-1:1;else if(code==WXK_HOME){keyboardIndex=-1;Update();return Event_Processed;}else if(code==WXK_END){keyboardIndex=DeleteButton;while(!Available(keyboardIndex))--keyboardIndex;Update();return Event_Processed;}
  if(step){int candidate=std::max(-1,keyboardIndex);for(int i=0;i<DeleteButton+2;i++){candidate+=step;if(candidate>DeleteButton)candidate=-1;if(candidate< -1)candidate=DeleteButton;if(Available(candidate)){keyboardIndex=candidate;break;}}Update();}return Event_Processed;
 }
protected:
 void OnDismiss()override{if(!choosing)ClosePalette();}
private:
 wxString Label(size_t i){return i<labels.size()?labels[i]:wxString();}
 wxStaticText* Heading(wxWindow* p,const wxString& text){auto* l=new wxStaticText(p,wxID_ANY,text);auto font=l->GetFont();font.SetWeight(wxFONTWEIGHT_BOLD);l->SetFont(font);l->SetForegroundColour(muted());return l;}
 bool Emit(int action,const wxString& color){auto utf8=color.ToUTF8();return callback&&callback(context,action,utf8.data())!=0;}
 bool Available(int index) {
  if (index < RecentStart) return true;
  if (index < CustomStart) return index - RecentStart < int(recent.size());
  if (index < AddButton) return index - CustomStart < int(custom.size());
  return index == AddButton ? add->IsEnabled() : remove->IsEnabled();
 }
 void Activate() {
  if (!Available(keyboardIndex)) return;
  if (keyboardIndex < 0) Select("", -1);
  else if (keyboardIndex < AddButton) chips[keyboardIndex]->activate();
  else if (keyboardIndex == AddButton) Choose();
  else Delete();
 }
 void Update(){
  for (int i = 0; i < AddButton; ++i) {
   auto* chip = chips[i];
   if (!chip) continue;
   if (i >= RecentStart) {
    bool isCustom = i >= CustomStart;
    const auto& palette = isCustom ? custom : recent;
    size_t slot = i - (isCustom ? CustomStart : RecentStart);
    chip->empty = slot >= palette.size();
    wxString color = chip->empty ? wxString() : palette[slot];
    if (color != chip->color) {
     chip->color = color;
     chip->SetName(color);
     chip->SetToolTip(color);
    }
   }
   chip->selected = !chip->empty && !selected.empty() && chip->color.CmpNoCase(selected) == 0
     && (i >= CustomStart ? customIndex == i - CustomStart : customIndex < 0);
   chip->keyboard = keyboardIndex == i;
   chip->Refresh();
  }
  if(chart){add->SetBackgroundColour(keyboardIndex==AddButton ? wxSystemSettings::GetColour(wxSYS_COLOUR_HIGHLIGHT) : GetBackgroundColour());add->SetForegroundColour(keyboardIndex==AddButton ? wxSystemSettings::GetColour(wxSYS_COLOUR_HIGHLIGHTTEXT) : add->GetParent()->GetForegroundColour());return;}
  count->SetLabel(wxString::Format("%zu / 16",custom.size()));add->Enable(custom.size()<16);remove->Enable(customIndex>=0&&customIndex<int(custom.size())&&custom[customIndex]==selected);
  automatic->SetLabel(Label(0)+(selected.empty()?wxString::FromUTF8("    ✓"):wxString()));Layout();
 }
 void Select(wxString color, int index) {
  if (!Emit(Apply, color)) return;
  if(chart){ClosePalette();return;}
  selected = color;
  customIndex = index;
  if (chips[RecentStart] && !color.empty()) {
   recent.erase(std::remove(recent.begin(), recent.end(), color), recent.end());
   recent.insert(recent.begin(), color);
   if (recent.size() > RecentCount) recent.pop_back();
   if (keyboardIndex >= RecentStart && keyboardIndex < CustomStart) keyboardIndex = RecentStart;
  }
  Update();
 }
 void Delete(){if(customIndex<0||customIndex>=int(custom.size()))return;if(Emit(Remove,custom[customIndex])){custom.erase(custom.begin()+customIndex);customIndex=-1;Update();}}
 void Choose(){
  if(!chart && custom.size()>=16)return;choosing=true;Dismiss();wxColourData data;data.SetChooseFull(true);data.SetColour(wxColour(selected.empty()?"#3D72B4":selected));for(size_t i=0;i<custom.size();i++)data.SetCustomColour(i,wxColour(custom[i]));
  wxColourDialog dialog(owner,&data);dialog.SetTitle(Label(5));bool accepted=dialog.ShowModal()==wxID_OK;
  if(accepted){
   wxString color=dialog.GetColourData().GetColour().GetAsString(wxC2S_HTML_SYNTAX).Upper();int index=-1;
   for(int i=0;i<int(custom.size());i++)if(custom[i]==color){index=i;break;}
   if(chart){choosing=false;Select(color,-1);return;}
   if(index<0&&Emit(Add,color)){index=int(custom.size());custom.push_back(color);}
   if(index>=0)Select(color,index);
  }
  choosing=false;Update();Popup(previousFocus);
 }
 void ClosePalette(){if(closing)return;closing=true;Dismiss();Destroy();}
};
struct ComboProxy {
 wxBitmapComboBox* combo;wxWeakRef<wxButton> button;Callback callback;void* context;
 void Refresh(){if(!button)return;auto selection=combo->GetSelection();button->SetLabel(combo->GetValue()+wxString::FromUTF8("  ⌄"));if(selection!=wxNOT_FOUND)button->SetBitmap(combo->GetItemBitmap(selection));button->Enable(combo->IsEnabled());}
};
std::unordered_map<wxWindow*,ComboProxy*> proxies;
}
extern "C" {
WXD_EXPORTED bool wxd_ColourPalette_FilterNative(void* event){return activePalette&&activePalette->NativeKey(event);}
WXD_EXPORTED void wxd_ColourPalette_Show(void* parent,int x,int y,const char* selected,int automaticRgb,const char* chartField,const char* custom,const char* recent,const char* labels,const char* names,const void* addIcon,const void* addDisabled,const void* deleteIcon,const void* deleteDisabled,Callback callback,void* context){if(!parent){if(callback)callback(context,Closed,"");return;}auto bitmap=[](const void* raw){return raw?*static_cast<const wxBitmapBundle*>(raw):wxBitmapBundle();};new Palette(static_cast<wxWindow*>(parent),wxPoint(x,y),selected,automaticRgb,chartField,custom,recent,labels,names,bitmap(addIcon),bitmap(addDisabled),bitmap(deleteIcon),bitmap(deleteDisabled),callback,context);}
WXD_EXPORTED void wxd_ColourPalette_ComboAnchor(void* raw,int* x,int* y){
 auto it=proxies.find(static_cast<wxWindow*>(raw));auto* w=it!=proxies.end()&&it->second->button?static_cast<wxWindow*>(it->second->button.get()):static_cast<wxWindow*>(raw);
 auto p=w->ClientToScreen(wxPoint(0,w->GetSize().y));*x=p.x;*y=p.y;
}
WXD_EXPORTED void wxd_ColourPalette_RefreshCombo(void* raw){auto it=proxies.find(static_cast<wxWindow*>(raw));if(it!=proxies.end())it->second->Refresh();}
WXD_EXPORTED void wxd_ColourPalette_BindCombo(void* raw,Callback callback,void* context){
 auto* combo=static_cast<wxBitmapComboBox*>(raw);if(!combo){if(callback)callback(context,Closed,"");return;}auto it=proxies.find(combo);if(it!=proxies.end()){auto* p=it->second;if(p->callback)p->callback(p->context,Closed,"");p->callback=callback;p->context=context;p->Refresh();return;}
 auto* button=new wxButton(combo->GetParent(),wxID_ANY,"",wxDefaultPosition,combo->GetSize(),wxBU_LEFT);button->SetMinSize(combo->GetMinSize());auto* p=new ComboProxy{combo,button,callback,context};proxies[combo]=p;
 if(auto* sizer=combo->GetContainingSizer())sizer->Replace(combo,button);else button->SetPosition(combo->GetPosition());combo->Hide();p->Refresh();
 button->Bind(wxEVT_BUTTON,[p](wxCommandEvent&){if(p->callback)p->callback(p->context,Open,"");});
 button->Bind(wxEVT_KEY_DOWN,[p](wxKeyEvent& e){if(e.AltDown()&&e.GetKeyCode()==WXK_DOWN){if(p->callback)p->callback(p->context,Open,"");}else e.Skip();});
 combo->Bind(wxEVT_DESTROY,[combo,p](wxWindowDestroyEvent& e){if(e.GetEventObject()==combo){if(p->callback)p->callback(p->context,Closed,"");proxies.erase(combo);if(p->button)p->button->Destroy();delete p;}e.Skip();});combo->GetParent()->Layout();
}
}
