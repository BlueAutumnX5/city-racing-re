from PIL import Image
im=Image.open(r'C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8212d435-5434-47d3-9691-446265fb6b51\scratchpad\build\junction\pics\new_tee_asphalt.png')
a=im.crop((300,100,400,600)); b=im.crop((907,100,1007,600))
o=Image.new('RGB',(420,1000)); o.paste(a.resize((200,1000),Image.NEAREST),(0,0)); o.paste(b.resize((200,1000),Image.NEAREST),(220,0)); o.save(r'C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8212d435-5434-47d3-9691-446265fb6b51\scratchpad\build\junction\pics\zoom_tee.png')
